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
    examples: BTreeMap<String, Value>,
    structural: BTreeMap<String, bool>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub check: String,
    pub matched: usize,
    pub examined: usize,
    pub points: u8,
    pub locked: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grade {
    pub simulated: bool,
    pub score: u8,
    pub checks: Vec<Decision>,
}

pub(crate) fn recorded(case: &Case, recording: &Recording, obs: &Observations) -> Option<Grade> {
    if !obs.simulated
        || obs.examples.len() != recording.examples.len()
        || obs.structural.keys().any(|key| {
            !case
                .checks
                .iter()
                .any(|c| c.kind == CheckKind::Structural && c.id == *key)
        })
    {
        return None;
    }
    let mut required = vec![];
    let mut improvements = vec![];
    let mut decisions = vec![];
    for check in &case.checks {
        let (matched, examined) = match check.kind {
            CheckKind::Fixture | CheckKind::Exact => {
                let mut matched = 0;
                let mut count = 0;
                for ex in recording.examples.iter().filter(|e| e.check == check.id) {
                    count += 1;
                    matched += usize::from(obs.examples.get(&ex.id)? == &ex.expected);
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
            CheckKind::Judged | CheckKind::Combined => return None,
        };
        let finding = binary((examined > 0).then_some(matched == examined));
        if check.improvement {
            improvements.push(finding);
        } else {
            required.push(finding);
        }
        decisions.push(Decision {
            check: check.id.clone(),
            matched,
            examined,
            points: 0,
            locked: false,
        });
    }
    let locked = required.contains(&Finding::Unmet);
    let points = Rubric {
        required: required.try_into().ok()?,
        improvements: improvements.try_into().ok()?,
    }
    .score()
    .ok()?;
    let mut base = points.required().iter();
    let mut extras = points.improvements().iter();
    for (check, decision) in case.checks.iter().zip(&mut decisions) {
        decision.locked = check.improvement && locked;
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
