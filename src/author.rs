//! Authoring records are reviewer data. Only Assignment is candidate input.
use crate::{identity::Digest, input, store};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

pub mod discovery;
mod jobs;
mod recorded;
pub use jobs::{AuthorDraft, AuthorPlan, Slot, Task};
pub(crate) use recorded::{SOURCE, revision as pool_revision};

pub const INSTRUCTIONS: &str = include_str!("../policies/authoring.md");

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub generator: String,
    pub settings: BTreeMap<String, String>,
    pub instructions: String,
    pub validation: String,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            generator: "recorded-author-v1".into(),
            settings: BTreeMap::from([
                ("model".into(), "recorded-cases-v1".into()),
                ("recipient".into(), "local".into()),
            ]),
            instructions: INSTRUCTIONS.into(),
            validation: "controls-v1".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Create,
    Extend,
    Repair,
    ProposeChecks,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub profile: Profile,
    pub operation: Operation,
    pub policy: Digest,
    pub generator: Digest,
    pub informed_by: Option<Digest>,
}
impl Profile {
    pub fn capture(
        &self,
        operation: Operation,
        informed_by: Option<Digest>,
    ) -> store::Result<Provenance> {
        if self.generator.trim().is_empty()
            || self.validation.trim().is_empty()
            || self.instructions.trim().is_empty()
        {
            return Err(store::Error::UnsafeData);
        }
        store::encode(self)?;
        let settings = store::encode(&(&self.generator, &self.settings))?;
        Ok(Provenance {
            profile: self.clone(),
            operation,
            policy: Digest::text(&self.instructions),
            generator: Digest::document(settings.as_bytes()),
            informed_by,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Work {
    Code { starter: String, entry: String },
    Writing { reader: String, channel: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub title: String,
    pub task: String,
    pub deliverable: String,
    pub work: Work,
    pub sources: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub decision: String,
    /// Public record name to an exact supporting excerpt.
    pub citations: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rationale {
    pub target: String,
    pub mistake: String,
    pub rules: Vec<Rule>,
    pub authority: String,
    pub superseded: String,
    pub precedence: String,
    pub boundary: String,
    pub preserve: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Issue {
    InvalidText,
    Incomplete,
    DecorativeSource,
    DisconnectedRules,
    UnresolvedConflict,
    ExposedEvidence,
    RepeatedDecision,
}

pub(crate) fn normalized(text: &str) -> String {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| !c.is_whitespace())
        .collect()
}
fn duplicate_key(text: &str) -> String {
    normalized(text)
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect()
}

impl Assignment {
    /// A deterministic preflight, followed by control validation and human review.
    /// Withheld values here are complete solutions and unseen inputs, never scores.
    pub fn check(
        &self,
        notes: &Rationale,
        withheld: &[&str],
        seen: &mut BTreeSet<Digest>,
    ) -> Result<Digest, Issue> {
        use Issue::*;
        store::encode(&(self, notes)).map_err(|_| InvalidText)?;
        let required = [
            &self.title,
            &self.task,
            &self.deliverable,
            &notes.target,
            &notes.mistake,
            &notes.boundary,
            &notes.preserve,
            &notes.precedence,
        ];
        if required.iter().any(|v| v.trim().is_empty())
            || !(3..=128).contains(&self.sources.len())
            || !(3..=128).contains(&notes.rules.len())
        {
            return Err(Incomplete);
        }
        match &self.work {
            Work::Code { starter, entry }
                if entry.trim().is_empty()
                    || !self.sources.get(starter).is_some_and(|s| s.contains(entry)) =>
            {
                return Err(Incomplete);
            }
            Work::Writing { reader, channel }
                if reader.trim().is_empty() || channel.trim().is_empty() =>
            {
                return Err(Incomplete);
            }
            _ => {}
        }
        let specific = match &self.work {
            Work::Code { starter, entry } => [starter, entry],
            Work::Writing { reader, channel } => [reader, channel],
        };
        let fields: Vec<_> = self
            .sources
            .values()
            .chain(self.sources.keys())
            .chain([&self.task, &self.deliverable, &self.title])
            .chain(specific)
            .map(|s| normalized(s))
            .collect();
        if withheld.is_empty() || withheld.len() > 4096 {
            return Err(Incomplete);
        }
        let mut remaining = input::FILE_LIMIT;
        for text in withheld {
            remaining = remaining.checked_sub(text.len()).ok_or(InvalidText)?;
            if text.trim().is_empty() || input::check_text(text).is_err() {
                return Err(InvalidText);
            }
            let answer = normalized(text);
            if fields.iter().any(|s| s.contains(&answer)) {
                return Err(ExposedEvidence);
            }
        }
        if self
            .sources
            .values()
            .map(|s| normalized(s))
            .collect::<BTreeSet<_>>()
            .len()
            != self.sources.len()
        {
            return Err(DecorativeSource);
        }
        let mut used = BTreeSet::new();
        let mut decisions = BTreeSet::new();
        for rule in &notes.rules {
            if rule.decision.trim().is_empty()
                || !decisions.insert(normalized(&rule.decision))
                || rule.citations.is_empty()
            {
                return Err(DisconnectedRules);
            }
            for (source, quote) in &rule.citations {
                let body = self.sources.get(source).ok_or(DecorativeSource)?;
                if source.trim().is_empty() || quote.trim().is_empty() || !body.contains(quote) {
                    return Err(DecorativeSource);
                }
                used.insert(source);
            }
        }
        if used.len() != self.sources.len() {
            return Err(DecorativeSource);
        }
        // Rules must form a connected graph through shared evidence.
        let mut linked: BTreeSet<_> = notes.rules[0].citations.keys().collect();
        loop {
            let old = linked.len();
            for r in &notes.rules {
                if r.citations.keys().any(|k| linked.contains(k)) {
                    linked.extend(r.citations.keys());
                }
            }
            if old == linked.len() {
                break;
            }
        }
        if linked.len() != self.sources.len() {
            return Err(DisconnectedRules);
        }
        if notes.authority == notes.superseded
            || !self.task.contains(&notes.precedence)
            || !notes.rules.iter().any(|r| {
                r.citations.contains_key(&notes.authority)
                    && r.citations.contains_key(&notes.superseded)
            })
        {
            return Err(UnresolvedConflict);
        }
        let target = duplicate_key(&notes.target);
        let mistake = duplicate_key(&notes.mistake);
        if target.is_empty() || mistake.is_empty() {
            return Err(Incomplete);
        }
        let key = Digest::list(&[Digest::text(&target), Digest::text(&mistake)]);
        if !seen.insert(key) {
            return Err(RepeatedDecision);
        }
        Ok(key)
    }
}

#[cfg(test)]
mod tests;
