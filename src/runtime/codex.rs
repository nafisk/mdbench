//! Offline contract for the proposed tool-free client. This module has no
//! network, process, credential or grant-issuance path.
pub mod transport;

use crate::{
    draft::Custom,
    evidence::structured,
    identity::{ActivityId, Digest},
    input,
    judge::Rating,
    policy::Stage,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

// The only model resolution attested by this scripted transport.
const FIXTURE_REVISION: &str = "fixture-2026-04-01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Author,
    Validate,
    Execute,
    Judge,
}

/// Digests describe the effective input, not a list of files the client could discover.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub purpose: Purpose,
    pub common: Digest,
    pub skill: Option<Digest>,
    pub public_data: Digest,
}

/// Only the selected stage's public data is available to the test transport.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Input<'a> {
    Author {
        brief: &'a str,
    },
    Validate {
        check: &'a str,
        sample: &'a str,
    },
    Execute {
        assignment: &'a str,
    },
    Judge {
        criteria: BTreeSet<&'a str>,
        answer: &'a str,
    },
}

#[derive(Serialize)]
pub struct Review<'a> {
    pub attempt: ActivityId,
    pub stage: &'a Stage,
    pub revision: &'a str,
    pub common: Digest,
    pub skill: Option<Digest>,
    pub input: Input<'a>,
    pub reserved: u64,
}

impl Review<'_> {
    /// For comparison with an independently selected, active rehearsal scope.
    /// This fingerprint cannot issue grants or reserve work.
    pub fn scope(&self) -> Result<Digest, Block> {
        let data =
            crate::store::encode(&("codex-rehearsal/v1", self)).map_err(|_| Block::Client)?;
        Ok(Digest::document(data.as_bytes()))
    }

    pub fn manifest(&self) -> Result<Manifest, Block> {
        if self.skill.is_some() && !matches!(self.input, Input::Execute { .. }) {
            return Err(Block::Client);
        }
        let present = |s: &str| !s.trim().is_empty();
        let purpose = match &self.input {
            Input::Author { brief } if present(brief) => Purpose::Author,
            Input::Validate { check, sample } if present(check) && present(sample) => {
                Purpose::Validate
            }
            Input::Execute { assignment } if present(assignment) => Purpose::Execute,
            Input::Judge { criteria, answer }
                if !criteria.is_empty()
                    && criteria.iter().all(|s| present(s))
                    && present(answer) =>
            {
                Purpose::Judge
            }
            _ => return Err(Block::Client),
        };
        let data =
            crate::store::encode(&("provider-input/v1", &self.input)).map_err(|_| Block::Client)?;
        Ok(Manifest {
            purpose,
            common: self.common,
            skill: self.skill,
            public_data: Digest::document(data.as_bytes()),
        })
    }
}

/// Events are supplied by the instrumented test transport, never parsed from
/// the model response. Only the final body can supply an answer.
pub enum Event<'a> {
    Request {
        attempt: ActivityId,
        client: &'a str,
        endpoint: &'a str,
        model: &'a str,
        maximum: u64,
        manifest: Manifest,
        ambient_instructions: Vec<Digest>,
        tools_enabled: bool,
    },
    Tool,
    Redirect,
    Final {
        attempt: ActivityId,
        revision: Option<&'a str>,
        charge: u64,
        body: &'a str,
    },
}

#[derive(Deserialize)]
#[serde(tag = "stage", rename_all = "snake_case", deny_unknown_fields)]
enum Body {
    Author {
        item: Custom,
    },
    Validate {
        check: String,
        observed: bool,
        evidence: String,
    },
    Execute {
        answer: String,
    },
    Judge {
        ratings: Vec<Rating>,
    },
}
fn conforms(reviewed: &Input<'_>, text: &str) -> bool {
    if !structured::unique(text) || input::check_text(text).is_err() {
        return false;
    }
    let Ok(body) = serde_json::from_str::<Body>(text) else {
        return false;
    };
    let present = |s: &str| !s.trim().is_empty() && input::check_text(s).is_ok();
    match (reviewed, body) {
        (Input::Author { .. }, Body::Author { item }) => {
            item.validate().is_ok()
                && !item.checks.is_empty()
                && item
                    .checks
                    .iter()
                    .chain(&item.improvements)
                    .all(|s| present(s))
        }
        (
            Input::Validate {
                check: expected, ..
            },
            Body::Validate {
                check,
                observed: _observed,
                evidence,
            },
        ) => check == *expected && present(&evidence),
        (Input::Execute { .. }, Body::Execute { answer }) => present(&answer),
        (Input::Judge { criteria, answer }, Body::Judge { ratings }) => {
            crate::judge::checked_ratings(ratings, criteria, answer).is_some()
        }
        _ => false,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    Authority,
    Client,
    Model,
    Budget,
    Sequence,
    Schema,
}

fn preflight(review: &Review<'_>) -> Result<(u64, Manifest, Digest), Block> {
    let stage = review.stage;
    let cap = stage.max_cost.ok_or(Block::Budget)?;
    if cap > review.reserved || !stage.resources.valid() {
        return Err(Block::Budget);
    }
    if !matches!(stage.model.as_str(), "fixture" | FIXTURE_REVISION)
        || review.revision != FIXTURE_REVISION
    {
        return Err(Block::Model);
    }
    if stage.agent != "codex-offline"
        || stage.recipient.is_empty()
        || stage.recipient.chars().any(char::is_whitespace)
        || input::check_text(&stage.recipient).is_err()
    {
        return Err(Block::Client);
    }
    let expected = review.manifest()?;
    let scope = review.scope()?;
    Ok((cap, expected, scope))
}

fn check_body(review: &Review<'_>, body: &str) -> Result<(), Block> {
    let stage = review.stage;
    if body.len() > input::FILE_LIMIT
        || body.len() as u64 > stage.resources.output_bytes
        || !conforms(&review.input, body)
    {
        return Err(Block::Schema);
    }
    Ok(())
}

/// Check each proposed handoff before consuming its response. This only
/// validates a rehearsal. No returned value can be used to settle a charge.
pub fn rehearse<'a>(
    review: &Review<'_>,
    events: impl IntoIterator<Item = Event<'a>>,
    mut active_scope: impl FnMut() -> Option<Digest>,
) -> Result<(), Block> {
    let (cap, expected, scope) = preflight(review)?;
    let stage = review.stage;
    if active_scope() != Some(scope) {
        return Err(Block::Authority);
    }
    let mut stream = events.into_iter();
    let mut next = || {
        if active_scope() != Some(scope) {
            return Err(Block::Authority);
        }
        let event = stream.next();
        if active_scope() != Some(scope) {
            return Err(Block::Authority);
        }
        match event {
            Some(Event::Tool | Event::Redirect) => Err(Block::Client),
            other => Ok(other),
        }
    };
    let Some(Event::Request {
        attempt,
        client,
        endpoint,
        model,
        maximum,
        manifest,
        ambient_instructions,
        tools_enabled,
    }) = next()?
    else {
        return Err(Block::Sequence);
    };
    if attempt != review.attempt {
        return Err(Block::Sequence);
    }
    if client != stage.agent
        || tools_enabled
        || !ambient_instructions.is_empty()
        || endpoint != stage.recipient
        || manifest != expected
    {
        return Err(Block::Client);
    }
    if model != stage.model {
        return Err(Block::Model);
    }
    if maximum > cap {
        return Err(Block::Budget);
    }
    let Some(Event::Final {
        attempt,
        revision,
        charge,
        body,
    }) = next()?
    else {
        return Err(Block::Sequence);
    };
    if attempt != review.attempt {
        return Err(Block::Sequence);
    }
    if revision != Some(review.revision) {
        return Err(Block::Model);
    }
    if charge > maximum {
        return Err(Block::Budget);
    }
    check_body(review, body)?;
    if next()?.is_some() {
        return Err(Block::Sequence);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
