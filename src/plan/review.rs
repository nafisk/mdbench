//! Plans are immutable local review documents. The approval and grant live separately.
use super::{Block, Candidate, Capabilities, Condition, Preview, prepare};
use crate::{
    draft::Draft,
    identity::{self, ActivityId, Digest},
    input::{self, Root, Skill},
    pack::{CheckKind, Pack},
    policy::{Denial, Estimate, Scope, Settings},
    store::{self, Store},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Store(store::Error),
    Blocked(Block),
    Denied(Denial),
    VerifierAssets,
    Stale,
}
impl Error {
    pub(crate) fn verifier_assets(err: store::Error) -> Self {
        match err {
            store::Error::Corrupt | store::Error::Missing => Self::VerifierAssets,
            other => Self::Store(other),
        }
    }
}

impl From<store::Error> for Error {
    fn from(e: store::Error) -> Self {
        Self::Store(e)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Store(e.into())
    }
}
type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub schema: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retirements: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparison: Option<crate::compare::Controls>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grading_manifest: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regrade: Option<crate::run::grade_set::Regrade>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ActivityId>,
    pub draft: ActivityId,
    pub draft_digest: Digest,
    pub candidate: Candidate,
    pub capabilities: Capabilities,
    pub settings: Settings,
    pub estimate: Estimate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_root: Option<Digest>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub condition_roots: BTreeMap<Digest, Option<Digest>>,
    pub files: BTreeMap<String, Digest>,
    pub judged: Vec<String>,
    pub authoring: Option<Digest>,
    pub calibration: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pilot: Option<crate::calibration::Pilot>,
}

impl Review {
    fn prefix(&self, pin: Digest) -> Result<String> {
        if !self.candidate.conditions().contains(&Condition::Skill(pin)) {
            return Err(Error::Stale);
        }
        if self.condition_roots.is_empty() {
            Ok(String::new())
        } else if self.condition_roots.contains_key(&pin) {
            Ok(format!("{pin}/"))
        } else {
            Err(Error::Stale)
        }
    }
    pub fn id(&self) -> Result<Digest> {
        Ok(Digest::document(store::encode(self)?.as_bytes()))
    }
}

fn snapshot_files<'a>(candidate: &Candidate, skill: &'a Skill) -> BTreeMap<&'a str, &'a str> {
    let mut files = BTreeMap::new();
    if let Skill::Reviewed(snapshot) = skill
        && candidate
            .conditions()
            .iter()
            .any(|c| matches!(c, Condition::Skill(_)))
    {
        files.insert("SKILL.md", snapshot.markdown());
        files.extend(
            snapshot
                .files()
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str())),
        );
    }
    files
}

impl Store {
    pub fn save_plan(
        &mut self,
        id: ActivityId,
        draft: &Draft,
        pack: &Pack,
        skill: &Skill,
        options: &Preview,
        settings: Settings,
    ) -> Result<Digest> {
        self.save_conditions(
            id,
            draft,
            pack,
            std::slice::from_ref(skill),
            options,
            settings,
        )
    }

    pub fn save_conditions(
        &mut self,
        id: ActivityId,
        draft: &Draft,
        pack: &Pack,
        skills: &[Skill],
        options: &Preview,
        settings: Settings,
    ) -> Result<Digest> {
        let skill = skills.first().ok_or(Error::Blocked(Block::MissingSkill))?;
        let mut candidate = prepare(draft, pack, skill, options).map_err(Error::Blocked)?;
        let mut condition_roots = BTreeMap::new();
        let mut files = BTreeMap::new();
        if skills.len() > 1 {
            if draft.setup().conditions == crate::draft::Conditions::WithoutSkill {
                return Err(Error::Blocked(Block::InvalidInput));
            }
            candidate.conditions.clear();
            for input in skills {
                let Skill::Reviewed(snapshot) = input else {
                    return Err(Error::Blocked(Block::MissingSkill));
                };
                let mut conditions = super::conditions(
                    crate::draft::Conditions::Skill,
                    input,
                    &options.capabilities,
                )
                .map_err(Error::Blocked)?;
                let pin = snapshot.digest("instruction");
                if condition_roots.insert(pin, snapshot.input_root).is_some() {
                    return Err(Error::Blocked(Block::InvalidInput));
                }
                candidate.conditions.append(&mut conditions);
                for (name, body) in snapshot_files(&candidate, input) {
                    files.insert(format!("{pin}/{name}"), body);
                }
            }
            if draft.setup().conditions == crate::draft::Conditions::Compare {
                candidate.conditions.push(Condition::WithoutSkill)
            }
            candidate.slots = candidate
                .members
                .len()
                .checked_mul(candidate.conditions.len())
                .and_then(|n| n.checked_mul(candidate.repetitions))
                .ok_or(Error::Blocked(Block::TooManyTrials))?;
        } else {
            for (name, body) in snapshot_files(&candidate, skill) {
                files.insert(name.to_string(), body);
            }
        }
        if options.pilot.as_ref().is_some_and(|p| !p.valid(&candidate)) {
            return Err(Error::Blocked(Block::InvalidInput));
        }
        let judged: Vec<_> = candidate
            .members()
            .iter()
            .filter(|m| {
                draft
                    .rows()
                    .iter()
                    .any(|row| row.id == m.id && row.custom.is_none())
                    && pack.manifest().cases.iter().any(|c| {
                        c.id == m.id
                            && c.checks.iter().any(|check| {
                                matches!(check.kind, CheckKind::Judged | CheckKind::Combined)
                            })
                    })
            })
            .map(|m| m.id.clone())
            .collect();
        let estimate = settings
            .estimate(&candidate, judged.len())
            .map_err(Error::Denied)?;
        let body = store::encode(draft)?;
        let draft_digest = Digest::document(body.as_bytes());
        if let Some(parent) = options.parent {
            self.get(parent)?;
        }
        let mut retirements = vec![];
        for pin in draft.rows().iter().filter_map(|item| item.origin) {
            for n in self.case_notices(pin)? {
                if n.action == crate::pack::registry::Action::Retire {
                    retirements.push(n.number)
                }
            }
        }
        retirements.sort_unstable();
        retirements.dedup();
        let mut review = Review {
            retirements,
            comparison: None,
            parent: options.parent,
            schema: 2,
            grading_manifest: Some(Digest::document(store::encode(pack.manifest())?.as_bytes())),
            regrade: None,
            condition_roots,
            input_root: match skill {
                Skill::Reviewed(snapshot) if !files.is_empty() => snapshot.input_root,
                _ => None,
            },
            draft: id,
            draft_digest,
            candidate,
            capabilities: options.capabilities.clone(),
            settings,
            estimate,
            judged,
            authoring: options.authoring,
            calibration: options.calibration,
            pilot: options.pilot.clone(),
            files: files
                .iter()
                .map(|(name, data)| (name.to_owned(), Digest::bytes(data.as_bytes())))
                .collect(),
        };
        review.comparison = Some(crate::compare::Controls::freeze(&review, draft)?);
        let text = store::encode(&review)?;
        let plan = Digest::document(text.as_bytes());
        let key = id.to_string();
        let revision = i64::try_from(draft.revision()).map_err(|_| Error::Stale)?;
        let tx = self.write()?;
        let existing = tx
            .query_row(
                "SELECT revision,digest FROM drafts WHERE id=?1 ORDER BY revision DESC LIMIT 1",
                [&key],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?;
        match existing {
            None => {
                tx.execute(
                    "INSERT INTO drafts VALUES(?1,?2,?3,?4)",
                    params![key, revision, draft_digest.to_string(), body],
                )?;
            }
            Some((n, digest)) if n == revision && digest == draft_digest.to_string() => {}
            _ => return Err(Error::Stale),
        }
        let inserted = tx.execute(
            "INSERT INTO review_plans VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO NOTHING",
            params![plan.to_string(), key, revision, text],
        )?;
        if inserted > 0 {
            for (name, data) in files {
                tx.execute(
                    "INSERT INTO reviewed_files VALUES(?1,?2,?3)",
                    params![plan.to_string(), name, data],
                )?;
            }
        }
        tx.commit()?;
        Ok(plan)
    }

    pub fn review(&self, plan: Digest) -> Result<Review> {
        let text: String = self.db.query_row(
            "SELECT document FROM review_plans WHERE id=?1",
            [plan.to_string()],
            |r| r.get(0),
        )?;
        let review: Review = store::decode(&text)?;
        if !matches!(review.schema, 1 | 2)
            || review.id()? != plan
            || review
                .pilot
                .as_ref()
                .is_some_and(|p| !p.valid(&review.candidate) || review.regrade.is_some())
        {
            return Err(Error::Stale);
        }
        Ok(review)
    }

    pub fn reviewed_files(&self, plan: Digest) -> Result<BTreeMap<String, String>> {
        let review = self.review(plan)?;
        let mut stmt = self
            .db
            .prepare("SELECT name,content FROM reviewed_files WHERE plan_id=?1")?;
        let mut rows = stmt.query([plan.to_string()])?;
        let mut result = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let name: String = row.get(0)?;
            let content: String = row.get(1)?;
            input::check_text(&content).map_err(|_| Error::Stale)?;
            if review.files.get(&name) != Some(&Digest::bytes(content.as_bytes())) {
                return Err(Error::Stale);
            }
            result.insert(name, content);
        }
        if result.len() != review.files.len() {
            return Err(Error::Stale);
        }
        for condition in review.candidate.conditions() {
            if let Condition::Skill(digest) = condition {
                let prefix = review.prefix(*digest)?;
                let mut attachments = review
                    .files
                    .iter()
                    .filter_map(|(key, &value)| {
                        key.strip_prefix(&prefix)
                            .map(|name| (name.to_owned(), value))
                    })
                    .collect::<BTreeMap<_, _>>();
                attachments.remove("SKILL.md");
                let entry = result
                    .get(&format!("{prefix}SKILL.md"))
                    .ok_or(Error::Stale)?;
                if identity::skill(entry.as_bytes(), &attachments, "instruction") != *digest {
                    return Err(Error::Stale);
                }
            }
        }
        Ok(result)
    }

    /// Scope the returned files to one condition, with no sibling names or content.
    pub(crate) fn condition_files(
        &self,
        plan: Digest,
        pin: Digest,
    ) -> Result<BTreeMap<String, String>> {
        let prefix = self.review(plan)?.prefix(pin)?;
        let files = self.reviewed_files(plan)?;
        Ok(files
            .into_iter()
            .filter_map(|(key, value)| {
                key.strip_prefix(&prefix)
                    .map(|name| (name.to_owned(), value))
            })
            .collect())
    }

    /// Recheck the effective plan, not a mutable path or a grant cached at review time.
    /// Admission must repeat this inside its write transaction before making a claim.
    pub fn check_review(
        &self,
        requested: Digest,
        approved: Digest,
        scope: &Scope,
        now: i64,
    ) -> Result<Review> {
        self.check_review_at(requested, approved, scope, now, None)
    }

    pub fn check_review_at(
        &self,
        requested: Digest,
        approved: Digest,
        scope: &Scope,
        now: i64,
        local: Option<&Root>,
    ) -> Result<Review> {
        let _snapshot = self
            .db
            .is_autocommit()
            .then(|| self.db.unchecked_transaction())
            .transpose()?;
        self.check_revision(requested, approved, scope, now, local, false)
    }

    pub(crate) fn check_revision(
        &self,
        requested: Digest,
        approved: Digest,
        scope: &Scope,
        now: i64,
        local: Option<&Root>,
        frozen: bool,
    ) -> Result<Review> {
        let review = self.review(requested)?;
        let frozen = frozen || review.regrade.is_some();
        let judge_only = review.regrade.as_ref().is_some_and(|g| !g.reverify);
        if judge_only {
            self.grading_manifest(&review)?;
        }
        scope
            .check(approved, requested, review.settings.budget, now)
            .map_err(Error::Denied)?;
        let (revision, body): (i64, String) = self.db.query_row(
            "SELECT revision,document FROM drafts WHERE id=?1 AND (NOT ?2 OR revision=?3)
             ORDER BY revision DESC LIMIT 1",
            params![
                review.draft.to_string(),
                frozen,
                i64::try_from(review.candidate.draft_revision()).map_err(|_| Error::Stale)?
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if revision as u64 != review.candidate.draft_revision()
            || Digest::document(body.as_bytes()) != review.draft_digest
        {
            return Err(Error::Stale);
        }
        if review.regrade.is_none() {
            self.reviewed_files(requested)?;
        }
        let draft: Draft = store::decode(&body)?;
        let source = review.candidate.source().revision;
        if source == crate::author::pool_revision() && !frozen {
            self.check_authored(&review, &draft)
                .map_err(|_| Error::Stale)?;
        }
        if draft.source().revision != source
            || draft.rows().len() != review.candidate.members().len()
        {
            return Err(Error::Stale);
        }
        for (row, member) in draft.rows().iter().zip(review.candidate.members()) {
            if row.id != member.id {
                return Err(Error::Stale);
            }
            if let Some(pin) = row.origin {
                let stored: String = self.db.query_row(
                    "SELECT digest FROM pack_members WHERE revision=?1 AND upstream=?2",
                    params![source.to_string(), row.id],
                    |r| r.get(0),
                )?;
                if stored != pin.to_string()
                    || self.case_notices(pin)?.iter().any(|n| {
                        n.action == crate::pack::registry::Action::Quarantine
                            || (!frozen && !review.retirements.contains(&n.number))
                    })
                {
                    return Err(Error::Stale);
                }
                if !judge_only {
                    let files = self.pinned_case(source, &member.id, local);
                    if review.regrade.is_some() {
                        files.map_err(Error::verifier_assets)?;
                    } else {
                        files?;
                    }
                }
            }
        }
        Ok(review)
    }
}
