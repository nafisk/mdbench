//! Validation of recorded semantic controls. Expected decisions stay outside
//! the projection sent to the independent judge.
use crate::{
    author::{Assignment, Rationale, Work, normalized},
    identity::{ActivityId, Digest},
    judge::{Rating, checked_ratings},
    store,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Serialize)]
pub struct Example {
    pub answer: String,
    pub derivation: String,
    /// Empty for the two worked solutions.
    pub expected_misses: BTreeSet<String>,
}

#[derive(Serialize)]
pub struct Brief {
    pub assignment: Assignment,
    pub rationale: Rationale,
    pub quantity: String,
    pub omit: String,
}

#[derive(Serialize)]
pub struct Projection<'a> {
    pub assignment: &'a Assignment,
    pub anchors: &'a BTreeMap<String, String>,
    pub answer: &'a str,
    pub derivation: &'a str,
}

#[derive(Serialize)]
pub struct Observation {
    pub session: ActivityId,
    pub input: Digest,
    pub ratings: Vec<Rating>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Issue {
    Incomplete,
    Conflict,
    Author,
    Reused,
    Disagreement,
}

#[derive(Serialize)]
pub struct Evidence {
    pub policy: Digest,
    pub simulated: bool,
    pub judge: Digest,
    pub observations: Vec<Observation>,
}

impl Projection<'_> {
    pub fn digest(&self) -> Result<Digest, Issue> {
        Ok(Digest::document(
            store::encode(self)
                .map_err(|_| Issue::Incomplete)?
                .as_bytes(),
        ))
    }
}

/// The caller provides the trusted playback adapter, separately from authored data.
/// A callback sees one example, with no answer key or previous session.
pub fn recorded(
    brief: &Brief,
    examples: &[Example; 4],
    author: Digest,
    judge: Digest,
    mut playback: impl FnMut(&Projection<'_>) -> Option<Observation>,
) -> Result<Evidence, Issue> {
    use Issue::*;
    if judge == author {
        return Err(Author);
    }
    let Work::Writing { reader, channel } = &brief.assignment.work else {
        return Err(Incomplete);
    };
    let answers: Vec<_> = examples.iter().map(|e| e.answer.as_str()).collect();
    brief
        .assignment
        .check(&brief.rationale, &answers, &mut BTreeSet::new())
        .map_err(|_| Incomplete)?;
    let mut anchors = BTreeMap::from([
        ("reader".into(), reader.clone()),
        ("channel".into(), channel.clone()),
        ("authority".into(), brief.rationale.precedence.clone()),
        ("quantity".into(), brief.quantity.clone()),
        ("omission".into(), brief.omit.clone()),
    ]);
    if anchors.values().any(|s| s.trim().is_empty()) {
        return Err(Incomplete);
    }
    for (i, rule) in brief.rationale.rules.iter().enumerate() {
        anchors.insert(format!("decision-{}", i + 1), rule.decision.clone());
    }
    let required = anchors.keys().map(String::as_str).collect::<BTreeSet<_>>();
    let mut reasons = BTreeSet::new();
    let mut worked = BTreeSet::new();
    let mut distinct = BTreeMap::new();
    for e in examples {
        let answer = normalized(&e.answer);
        let derivation = normalized(&e.derivation);
        if answer.is_empty()
            || derivation.is_empty()
            || e.expected_misses.iter().any(|k| !anchors.contains_key(k))
        {
            return Err(Incomplete);
        }
        if let Some(earlier) = distinct.insert(answer.clone(), &e.expected_misses)
            && (earlier != &e.expected_misses || !earlier.is_empty())
        {
            return Err(Conflict);
        }
        if e.expected_misses.is_empty() {
            worked.insert((answer, derivation));
        } else {
            reasons.insert(&e.expected_misses);
        }
    }
    if worked.len() != 2 || reasons.len() != 2 {
        return Err(Conflict);
    }
    let policy = Digest::document(
        store::encode(&("writing/v1", brief, examples, author, judge))
            .map_err(|_| Incomplete)?
            .as_bytes(),
    );
    let mut sessions = HashSet::new();
    let mut observations = vec![];
    for e in examples {
        let request = Projection {
            assignment: &brief.assignment,
            anchors: &anchors,
            answer: &e.answer,
            derivation: &e.derivation,
        };
        let input = request.digest()?;
        let observation = playback(&request).ok_or(Incomplete)?;
        if !sessions.insert(observation.session) {
            return Err(Reused);
        }
        if observation.input != input {
            return Err(Conflict);
        }
        let ratings = checked_ratings(
            observation.ratings.clone(),
            &required,
            &format!("{}\n{}", e.answer, e.derivation),
        )
        .ok_or(Incomplete)?;
        let misses = ratings
            .values()
            .filter(|r| !r.met)
            .map(|r| r.criterion.clone())
            .collect::<BTreeSet<_>>();
        if misses != e.expected_misses {
            return Err(Disagreement);
        }
        observations.push(observation);
    }
    let evidence = Evidence {
        policy,
        simulated: true,
        judge,
        observations,
    };
    store::encode(&evidence).map_err(|_| Incomplete)?;
    Ok(evidence)
}
