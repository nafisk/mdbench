//! Local selection only. A proposal never invokes a generator or starts a trial.
mod persistence;
use crate::{
    identity::Digest,
    input,
    pack::{Case, Pack, Track},
};
pub use persistence::{Edit, EditError};
use std::{collections::BTreeSet, num::NonZeroUsize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Conditions {
    Skill,
    WithoutSkill,
    Compare,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Setup {
    pub source: Option<String>,
    pub pin: Option<Digest>,
    pub split: Option<String>,
    pub seed: Option<u64>,
    pub behaviors: BTreeSet<String>,
    pub count: usize,
    pub limit: usize,
    pub trials: NonZeroUsize,
    pub workers: Option<NonZeroUsize>,
    pub conditions: Conditions,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            source: None,
            pin: None,
            split: None,
            seed: None,
            behaviors: BTreeSet::new(),
            count: 10,
            limit: usize::MAX,
            trials: NonZeroUsize::MIN,
            workers: None,
            conditions: Conditions::Skill,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Label {
    Full,
    Subset,
    Modified,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Source {
    pub name: String,
    pub release: String,
    pub revision: Digest,
    pub track: Track,
    pub total: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Custom {
    pub assignment: String,
    pub setup: String,
    pub expected: Option<String>,
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub improvements: Vec<String>,
}
impl Custom {
    pub(crate) fn validate(&self) -> Result<()> {
        if self.assignment.trim().is_empty() || self.setup.trim().is_empty() {
            return Err(Error::InvalidEdit);
        }
        let mut budget = input::FILE_LIMIT;
        for text in [&self.assignment, &self.setup]
            .into_iter()
            .chain(&self.expected)
            .chain(&self.checks)
            .chain(&self.improvements)
        {
            budget = budget.checked_sub(text.len()).ok_or(Error::InvalidEdit)?;
            input::check_text(text).map_err(|_| Error::InvalidEdit)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub origin: Option<Digest>,
    pub title: String,
    pub behavior: String,
    pub custom: Option<Custom>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidCount,
    Available(usize),
    Minimum(usize),
    WholeSplit(usize),
    ChooseSplit,
    UnknownSource,
    OfferGeneration,
    ConfirmRemoval(Vec<String>),
    UnknownCase,
    Duplicate,
    InvalidEdit,
}
type Result<T> = std::result::Result<T, Error>;

pub fn count(text: &str) -> Result<usize> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::InvalidCount);
    }
    text.parse::<NonZeroUsize>()
        .map(NonZeroUsize::get)
        .map_err(|_| Error::InvalidCount)
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Draft {
    setup: Setup,
    source: Source,
    revision: u64,
    catalog: Vec<Item>,
    upstream_ids: BTreeSet<String>,
    rows: Vec<Item>,
    minimum: usize,
    whole: Option<usize>,
}

impl Draft {
    pub(crate) fn for_replay(mut self, conditions: Conditions) -> Self {
        self.setup.conditions = conditions;
        self.revision = 1;
        self
    }

    pub fn workload(
        &mut self,
        conditions: Conditions,
        trials: NonZeroUsize,
        workers: Option<NonZeroUsize>,
    ) {
        if (self.setup.conditions, self.setup.trials, self.setup.workers)
            != (conditions, trials, workers)
        {
            self.setup.conditions = conditions;
            self.setup.trials = trials;
            self.setup.workers = workers;
            self.commit();
        }
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn rows(&self) -> &[Item] {
        &self.rows
    }

    pub fn label(&self) -> Label {
        if self.rows.iter().any(|r| r.custom.is_some()) {
            Label::Modified
        } else if self.rows.len() == self.source.total {
            Label::Full
        } else {
            Label::Subset
        }
    }

    /// The caller supplies the local capability, lifecycle and access decision for each case.
    pub fn select(
        packs: &[&Pack],
        setup: Setup,
        eligible: impl Fn(&Pack, &Case) -> bool,
    ) -> Result<Self> {
        if setup.count == 0 {
            return Err(Error::InvalidCount);
        }
        if setup.count > setup.limit {
            return Err(Error::Available(setup.limit));
        }
        if setup.pin.is_some() && setup.source.is_none() {
            return Err(Error::UnknownSource);
        }
        for field in setup
            .source
            .iter()
            .chain(&setup.split)
            .chain(&setup.behaviors)
        {
            if field.trim().is_empty()
                || field.len() > input::FILE_LIMIT
                || input::check_text(field).is_err()
            {
                return Err(Error::InvalidEdit);
            }
        }
        let mut best = None;
        let mut error = if setup.source.is_none() {
            Error::OfferGeneration
        } else {
            Error::UnknownSource
        };
        for pack in packs {
            let manifest = pack.manifest();
            if setup.source.as_ref().is_some_and(|s| s != &manifest.source)
                || setup.pin.is_some_and(|id| id != pack.revision())
            {
                continue;
            }
            let split = match (&setup.split, manifest.splits.as_slice()) {
                (None, []) => None,
                (None, [only]) => Some(only),
                (Some(name), splits) if splits.iter().any(|s| s.name == *name) => {
                    splits.iter().find(|s| s.name == *name)
                }
                _ => {
                    error = Error::ChooseSplit;
                    continue;
                }
            };
            let by_id: std::collections::BTreeMap<_, _> =
                manifest.cases.iter().map(|c| (&c.id, c)).collect();
            let mut candidates: Vec<_> = match split {
                Some(split) => split.members.iter().map(|id| by_id[id]).collect(),
                None => manifest.cases.iter().collect(),
            };
            let whole = split.filter(|s| s.indivisible).map(|s| s.members.len());
            let minimum = split.map_or(1, |s| s.minimum);
            candidates.retain(|c| eligible(pack, c));
            if candidates.is_empty() && setup.source.is_none() {
                continue;
            }
            if let Some(seed) = setup.seed {
                candidates.sort_by_cached_key(|c| {
                    Digest::list(&[Digest::integer(seed.into()), Digest::text(&c.id)])
                });
            }
            let mut seen = BTreeSet::new();
            let mut ordered = Vec::new();
            for case in candidates {
                let wanted = setup.behaviors.contains(&case.behavior);
                let first = seen.insert(&case.behavior);
                ordered.push((!first, !wanted, case));
            }
            let matches = setup.behaviors.iter().filter(|b| seen.contains(b)).count();
            if setup.source.is_none() && !setup.behaviors.is_empty() && matches == 0 {
                continue;
            }
            if setup.seed.is_some() || !setup.behaviors.is_empty() || seen.len() != ordered.len() {
                ordered.sort_by_key(|&(repeat, other, _)| (repeat, other));
            }
            let catalog = ordered
                .into_iter()
                .map(|(_, _, case)| Item {
                    id: case.id.clone(),
                    origin: pack.case_revision(&case.id),
                    title: case.title.clone(),
                    behavior: case.behavior.clone(),
                    custom: None,
                })
                .collect();
            let mut draft = Self {
                setup: setup.clone(),
                source: Source {
                    name: manifest.source.clone(),
                    revision: pack.revision(),
                    release: manifest.release.clone(),
                    track: manifest.track,
                    total: manifest.cases.len(),
                },
                rows: Vec::new(),
                catalog,
                upstream_ids: manifest.cases.iter().map(|case| case.id.clone()).collect(),
                revision: 0,
                minimum,
                whole,
            };
            draft.setup.split = split.map(|s| s.name.clone());
            if let Err(e) = draft.resize(setup.count, &[]) {
                error = match (error, e) {
                    (Error::Available(a), Error::Available(b)) => Error::Available(a.max(b)),
                    (_, e) => e,
                };
                continue;
            }
            let rank = (
                std::cmp::Reverse(matches.min(setup.count)),
                std::cmp::Reverse(seen.len().min(setup.count)),
                manifest.source.as_str(),
                pack.revision(),
            );
            if best.as_ref().is_none_or(|(score, _)| rank < *score) {
                best = Some((rank, draft));
            }
        }
        best.map(|(_, d)| d).ok_or(error)
    }

    fn commit(&mut self) {
        self.setup.count = self.rows.len();
        self.revision += 1;
    }
    fn check_size(&self, size: usize) -> Result<()> {
        if size == 0 {
            return Err(Error::InvalidCount);
        }
        if let Some(n) = self.whole
            && size != n
        {
            return Err(Error::WholeSplit(n));
        }
        if size < self.minimum {
            return Err(Error::Minimum(self.minimum));
        }
        if size > self.setup.limit {
            return Err(Error::Available(self.setup.limit));
        }
        Ok(())
    }

    /// Shrinking requires explicit consent for every edited row that would be lost.
    pub fn resize(&mut self, size: usize, confirmed: &[&str]) -> Result<()> {
        self.resize_eligible(size, confirmed, |_| true)
    }
    fn resize_eligible(
        &mut self,
        size: usize,
        confirmed: &[&str],
        eligible: impl Fn(&Item) -> bool,
    ) -> Result<()> {
        self.check_size(size)?;
        if size == self.rows.len() {
            return Ok(());
        }
        if size < self.rows.len() {
            let edited: Vec<_> = self.rows[size..]
                .iter()
                .filter(|r| r.custom.is_some() && !confirmed.contains(&r.id.as_str()))
                .map(|r| r.id.clone())
                .collect();
            if !edited.is_empty() {
                return Err(Error::ConfirmRemoval(edited));
            }
            self.rows.truncate(size);
        } else {
            let taken: BTreeSet<_> = self.rows.iter().map(|r| r.id.as_str()).collect();
            let extra = self
                .catalog
                .iter()
                .filter(|c| !taken.contains(c.id.as_str()) && eligible(c));
            let missing = size - self.rows.len();
            let additions: Vec<_> = extra.take(missing).cloned().collect();
            if additions.len() < missing {
                return Err(Error::Available(self.rows.len() + additions.len()));
            }
            self.rows.extend(additions);
        }
        self.commit();
        Ok(())
    }

    fn position(&self, id: &str) -> Result<usize> {
        self.rows
            .iter()
            .position(|r| r.id == id)
            .ok_or(Error::UnknownCase)
    }

    pub fn edit(&mut self, id: &str, content: Custom) -> Result<()> {
        let index = self.position(id)?;
        content.validate()?;
        if self.rows[index].origin.is_none() {
            self.rows[index].behavior = content.assignment.clone();
        }
        self.rows[index].custom = Some(content);
        self.commit();
        Ok(())
    }

    pub fn add(&mut self, id: &str, content: Custom) -> Result<()> {
        self.check_size(self.rows.len() + 1)?;
        if id.trim().is_empty() || id.len() > input::FILE_LIMIT || input::check_text(id).is_err() {
            return Err(Error::InvalidEdit);
        }
        if self.upstream_ids.contains(id) || self.position(id).is_ok() {
            return Err(Error::Duplicate);
        }
        content.validate()?;
        self.rows.push(Item {
            id: id.to_owned(),
            origin: None,
            title: id.to_owned(),
            behavior: content.assignment.clone(),
            custom: Some(content),
        });
        self.commit();
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        let index = self.position(id)?;
        self.check_size(self.rows.len() - 1)?;
        self.rows.remove(index);
        self.commit();
        Ok(())
    }

    pub fn replace(&mut self, id: &str, replacement: &str) -> Result<()> {
        let index = self.position(id)?;
        if self.position(replacement).is_ok() {
            return Err(Error::Duplicate);
        }
        self.rows[index] = self
            .catalog
            .iter()
            .find(|r| r.id == replacement)
            .ok_or(Error::UnknownCase)?
            .clone();
        self.commit();
        Ok(())
    }
}
