//! A trusted, typed comparison of synthetic observations. Never interpret or run a patch.
use crate::{
    pack::{Case, CheckKind, controls::Recording},
    score::{Finding, Rubric, binary},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Observations {
    pub simulated: bool,
    pub answer: crate::identity::Digest,
    pub(crate) examples: BTreeMap<String, Value>,
    pub(crate) structural: BTreeMap<String, bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub check: String,
    pub matched: usize,
    pub examined: usize,
    pub points: u8,
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<crate::judge::Rating>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grade {
    pub simulated: bool,
    pub score: u8,
    pub checks: Vec<Decision>,
}

pub(crate) fn recorded(case: &Case, recording: &Recording, obs: &Observations) -> Option<Grade> {
    let decisions = findings(case, recording, obs)?;
    apply(case, decisions, &BTreeMap::new())
}

/// The trusted coordinator sends one JSON input and compares one JSON value.
/// The transport never receives the full example, expected value or next input.
/// This boundary alone provides no process isolation or measured provenance.
pub fn check_one(
    example: &crate::pack::controls::Example,
    observe: impl FnOnce(&[u8]) -> Option<Vec<u8>>,
) -> Option<bool> {
    let input = serde_json::to_vec(&example.input).ok()?;
    if input.len() > crate::input::FILE_LIMIT {
        return None;
    }
    let raw = observe(&input)?;
    if raw.len() > crate::input::FILE_LIMIT {
        return None;
    }
    let text = std::str::from_utf8(&raw).ok()?;
    if !crate::evidence::structured::unique(text) {
        return None;
    }
    let observed: Value = serde_json::from_str(text).ok()?;
    Some(observed == example.expected)
}

pub(crate) fn findings(
    case: &Case,
    recording: &Recording,
    obs: &Observations,
) -> Option<Vec<Decision>> {
    if case.verifier != crate::pack::Verifier::RecordedV1
        || !obs.simulated
        || obs.examples.len() != recording.examples.len()
        || obs.structural.keys().any(|key| {
            !case.checks.iter().any(|c| {
                matches!(c.kind, CheckKind::Structural | CheckKind::Judged) && c.id == *key
            })
        })
    {
        return None;
    }
    let mut decisions = vec![];
    for check in &case.checks {
        let (matched, examined) = match check.kind {
            CheckKind::Fixture | CheckKind::Exact | CheckKind::Combined => {
                let mut matched = 0;
                let mut count = 0;
                for ex in recording.examples.iter().filter(|e| e.check == check.id) {
                    count += 1;
                    let saved = obs.examples.get(&ex.id)?;
                    matched += usize::from(check_one(ex, |_| serde_json::to_vec(saved).ok())?);
                }
                if count == 0 {
                    return None;
                }
                (matched, count)
            }
            CheckKind::Structural => match obs.structural.get(&check.id) {
                Some(met) => (usize::from(*met), 1),
                None => (0, 0),
            },
            CheckKind::Judged => (0, 0),
        };
        decisions.push(Decision {
            check: check.id.clone(),
            matched,
            examined,
            points: 0,
            locked: false,
            rating: None,
            explanation: None,
        });
    }
    Some(decisions)
}

pub(crate) fn apply(
    case: &Case,
    mut decisions: Vec<Decision>,
    ratings: &BTreeMap<String, crate::judge::Rating>,
) -> Option<Grade> {
    let mut required = vec![];
    let mut improvements = vec![];
    if case.checks.len() != decisions.len() {
        return None;
    }
    for (check, d) in case.checks.iter().zip(&mut decisions) {
        if check.id != d.check || d.matched > d.examined {
            return None;
        }
        let verified = binary((d.examined > 0).then_some(d.matched == d.examined));
        let rating = ratings.get(&check.id).cloned();
        let vote = binary(rating.as_ref().map(|r| r.met));
        let finding = match check.kind {
            CheckKind::Judged => vote,
            CheckKind::Combined => {
                if verified == Finding::Missing {
                    return None;
                }
                if vote != Finding::Missing && vote != verified {
                    d.explanation = Some(if verified == Finding::Unmet {
                        "The judge agreed, but a mandatory check failed.".into()
                    } else {
                        "The verified facts were correct. The recommendation missed the criterion."
                            .into()
                    });
                }
                if verified == Finding::Unmet {
                    Finding::Unmet
                } else {
                    vote
                }
            }
            _ if rating.is_some() => return None,
            _ => verified,
        };
        d.rating = rating;
        if check.improvement {
            improvements.push(finding)
        } else {
            required.push(finding)
        }
    }
    let locked = required.contains(&Finding::Unmet);
    let points = Rubric {
        required: required.try_into().ok()?,
        improvements: improvements.try_into().ok()?,
    }
    .score()
    .ok()?;
    let unmet = case
        .checks
        .iter()
        .filter(|c| !c.improvement)
        .zip(points.required())
        .filter(|(_, p)| **p == 0)
        .map(|(c, _)| c.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut base = points.required().iter();
    let mut extras = points.improvements().iter();
    for (check, decision) in case.checks.iter().zip(&mut decisions) {
        decision.locked = check.improvement && locked;
        if decision.locked {
            let mut explanation = decision
                .explanation
                .take()
                .map(|r| format!("{r} "))
                .unwrap_or_default();
            explanation.push_str(&format!("Requires {unmet}."));
            decision.explanation = Some(explanation);
        }
        decision.points = if check.improvement {
            u8::from(*extras.next()? == crate::score::Bonus::Earned)
        } else {
            *base.next()?
        };
    }
    Some(Grade {
        simulated: true,
        score: points.total(),
        checks: decisions,
    })
}

#[cfg(test)]
mod qualification;
