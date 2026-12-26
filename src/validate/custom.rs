//! Explicitly reviewed deterministic controls. A proposal has no authority
//! to install a check, supply a command or select its own scoring rule.
use crate::{author::normalized, draft::Custom, identity::Digest, metrics::Policy, store};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Check {
    Equals(String),
    Contains(String),
    Omits(String),
    MaxChars(u32),
}

impl Check {
    pub fn matches(&self, text: &str) -> Option<bool> {
        match self {
            Self::Equals(s) if !s.trim().is_empty() => Some(text == s),
            Self::Contains(s) if !s.trim().is_empty() => Some(text.contains(s)),
            Self::Omits(s) if !s.trim().is_empty() => Some(!text.contains(s)),
            Self::MaxChars(n) if (1..=1_048_576).contains(n) => {
                Some(text.chars().count() <= *n as usize)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub decision: String,
    pub check: Check,
    pub accepted: String,
    pub counterexample: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Issue {
    Missing,
    SeparateSuite,
    Review,
    Conflict,
}

pub fn preview(item: &Custom, pairs: &[Pair], scoring: &Policy) -> Result<Digest, Issue> {
    use Issue::*;
    item.validate().map_err(|_| Missing)?;
    if item.checks.is_empty() || item.checks.len() != pairs.len() || pairs.len() > 128 {
        return Err(Missing);
    }
    match scoring {
        Policy::TenPoint if pairs.len() == 4 && item.improvements.len() == 2 => {}
        Policy::Binary | Policy::Exact if item.improvements.is_empty() => {}
        _ => return Err(SeparateSuite),
    }
    let id = store::encode(&("custom-controls/v1", item, pairs, scoring)).map_err(|_| Missing)?;
    let mut names = BTreeSet::new();
    for name in item.checks.iter().chain(&item.improvements) {
        if name.trim().is_empty() || !names.insert(normalized(name)) {
            return Err(Conflict);
        }
    }
    for (name, pair) in item.checks.iter().zip(pairs) {
        if name != &pair.decision
            || pair.accepted.trim().is_empty()
            || pair.counterexample.trim().is_empty()
        {
            return Err(Missing);
        }
        if pair.check.matches(&pair.accepted) != Some(true)
            || pair.check.matches(&pair.counterexample) != Some(false)
        {
            return Err(Conflict);
        }
    }
    Ok(Digest::document(id.as_bytes()))
}

pub fn approve(
    item: &Custom,
    pairs: &[Pair],
    scoring: &Policy,
    reviewed: Digest,
) -> Result<Digest, Issue> {
    let subject = preview(item, pairs, scoring)?;
    if subject != reviewed {
        return Err(Issue::Review);
    }
    Ok(Digest::list(&[Digest::text("approved-custom/v1"), subject]))
}
