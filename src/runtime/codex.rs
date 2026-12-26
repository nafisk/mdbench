//! Offline contract for the proposed tool-free client. This module has no
//! network, process, credential or grant-issuance path.
use crate::{
    draft::Custom, evidence::structured, identity::Digest, input, judge::Rating, policy::Stage,
};
use serde::Deserialize;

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

pub struct Review<'a> {
    pub stage: &'a Stage,
    pub revision: &'a str,
    pub manifest: Manifest,
    pub reserved: u64,
}

/// Events are supplied by the instrumented test transport, never parsed from
/// the model response. Only the final body can supply an answer.
pub enum Event<'a> {
    Request {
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
fn conforms(purpose: Purpose, text: &str) -> bool {
    if !structured::unique(text) || input::check_text(text).is_err() {
        return false;
    }
    let Ok(body) = serde_json::from_str::<Body>(text) else {
        return false;
    };
    let present = |s: &str| !s.trim().is_empty() && input::check_text(s).is_ok();
    match (purpose, body) {
        (Purpose::Author, Body::Author { item }) => {
            item.validate().is_ok()
                && !item.checks.is_empty()
                && item.checks.iter().all(|s| present(s))
        }
        (
            Purpose::Validate,
            Body::Validate {
                check,
                observed: _observed,
                evidence,
            },
        ) => present(&check) && present(&evidence),
        (Purpose::Execute, Body::Execute { answer }) => present(&answer),
        (Purpose::Judge, Body::Judge { ratings }) => {
            !ratings.is_empty()
                && ratings
                    .iter()
                    .all(|r| present(&r.criterion) && present(&r.reason) && present(&r.quote))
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

/// Check each proposed handoff before consuming its response. This only
/// validates a rehearsal. No returned value can be used to settle a charge.
pub fn rehearse<'a>(
    review: &Review<'_>,
    events: impl IntoIterator<Item = Event<'a>>,
    mut authorized: impl FnMut() -> bool,
) -> Result<(), Block> {
    let stage = review.stage;
    if !authorized() {
        return Err(Block::Authority);
    }
    let cap = stage.max_cost.ok_or(Block::Budget)?;
    if cap > review.reserved || !stage.resources.valid() {
        return Err(Block::Budget);
    }
    if review.revision.trim().is_empty()
        || review.revision == stage.model
        || stage.model.trim().is_empty()
    {
        return Err(Block::Model);
    }
    if stage.agent != "codex-offline"
        || stage.recipient.trim().is_empty()
        || (review.manifest.purpose == Purpose::Judge && review.manifest.skill.is_some())
    {
        return Err(Block::Client);
    }
    let mut stream = events.into_iter();
    let mut next = || {
        if !authorized() {
            return Err(Block::Authority);
        }
        match stream.next() {
            Some(Event::Tool | Event::Redirect) => Err(Block::Client),
            other => Ok(other),
        }
    };
    let Some(Event::Request {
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
    if tools_enabled
        || !ambient_instructions.is_empty()
        || endpoint != stage.recipient
        || manifest != review.manifest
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
        revision,
        charge,
        body,
    }) = next()?
    else {
        return Err(Block::Sequence);
    };
    if revision != Some(review.revision) {
        return Err(Block::Model);
    }
    if charge > maximum {
        return Err(Block::Budget);
    }
    if body.len() > input::FILE_LIMIT
        || body.len() as u64 > stage.resources.output_bytes
        || !conforms(manifest.purpose, body)
    {
        return Err(Block::Schema);
    }
    if next()?.is_some() {
        return Err(Block::Sequence);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
