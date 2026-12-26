//! Single-use, zero-cost execution transport. Only the trusted operator supplies
//! the channel. Client-provided URLs, headers, tools and metadata never cross it.
use super::{Block, FIXTURE_REVISION, Input, Review, check_body, preflight};
use crate::{
    evidence::structured,
    identity::{ActivityId, Digest},
    input,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const ENDPOINT: &str = "loopback-mock/v1/responses";
const MAX_REQUEST: usize = 256 * 1024;
const MAX_REPLY: usize = 64 * 1024;
const MAX_TOKENS: u64 = 128;

// Reviewed, non-forwardable scaffolding from the pinned macOS 0.180.0 client.
// Only the trusted launcher's temporary path and UTC date vary across launches.
const SKILLS: &str = "af9c36dc6af9e1a495e2a747a8a0af8259e31591b9c7713a25ef4e34fdbd4fc0";
const PERMISSIONS: &str = "29dad5ed6993c5e717376e0a1c84d54ab60ee593510916ac6cee4295e803315d";
const ENVIRONMENT: &str = "98dc15de4db208d023cb59f9fb36af8421478dbb44360bede5f877a8c7a438cd";
const CLIENT_TOOLS: &str = "a24df740c9e64095e9e36d161eb816573f80b3bb49f2fbacd9acb9116f745950";

pub struct Instructions<'a> {
    pub common: &'a str,
    pub developer: &'a str,
    pub skill: Option<&'a str>,
}

impl Instructions<'_> {
    pub fn common_digest(&self) -> Digest {
        Digest::list(&[Digest::text(self.common), Digest::text(self.developer)])
    }
}

pub struct Launch<'a> {
    pub root: &'a str,
    pub utc_date: &'a str,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}

#[derive(Debug, Serialize)]
pub struct Receipt {
    pub attempt: ActivityId,
    pub scope: Digest,
    pub model: String,
    pub usage: Usage,
    pub body: String,
}

fn pinned(bytes: &[u8], digest: &str) -> bool {
    Digest::document(bytes).to_string() == digest
}

fn schema() -> Value {
    json!({
        "type": "json_schema", "name": "codex_output_schema", "strict": true,
        "schema": {
            "type": "object", "additionalProperties": false,
            "required": ["stage", "answer"],
            "properties": {
                "stage": {"type": "string", "enum": ["execute"]},
                "answer": {"type": "string"}
            }
        }
    })
}

fn decode(bytes: &[u8], limit: usize) -> Result<Value, Block> {
    if bytes.len() > limit {
        return Err(Block::Budget);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Block::Schema)?;
    if !structured::unique(text) {
        return Err(Block::Schema);
    }
    serde_json::from_str(text).map_err(|_| Block::Schema)
}

fn content<'a>(message: &'a Value, role: &str, count: usize) -> Result<Vec<&'a str>, Block> {
    let parts = message["content"].as_array().ok_or(Block::Client)?;
    if message["type"] != "message" || message["role"] != role || parts.len() != count {
        return Err(Block::Client);
    }
    parts
        .iter()
        .map(|part| {
            if part["type"] != "input_text" {
                return Err(Block::Client);
            }
            part["text"].as_str().ok_or(Block::Client)
        })
        .collect()
}

/// Bind one active review to one exchange. The launcher owns the pinned
/// channel and the lease. No public CLI option can authorize this adapter.
pub struct Transport<'a> {
    review: &'a Review<'a>,
    instructions: Instructions<'a>,
    scope: Digest,
}

impl<'a> Transport<'a> {
    pub fn new(review: &'a Review<'a>, instructions: Instructions<'a>) -> Result<Self, Block> {
        let (cap, manifest, scope) = preflight(review)?;
        if cap != 0 || review.reserved != 0 || review.stage.retries != 0 {
            return Err(Block::Budget);
        }
        if !matches!(review.input, Input::Execute { .. })
            || review.stage.recipient != ENDPOINT
            || review.stage.model != FIXTURE_REVISION
            || instructions.common_digest() != manifest.common
            || instructions.skill.map(Digest::text) != manifest.skill
        {
            return Err(Block::Client);
        }
        Ok(Self {
            review,
            instructions,
            scope,
        })
    }

    fn project(&self, launch: Launch<'_>, raw: &[u8]) -> Result<Vec<u8>, Block> {
        let req = decode(raw, MAX_REQUEST)?;
        let Input::Execute { assignment } = self.review.input else {
            return Err(Block::Client);
        };
        let instr = &self.instructions;
        let messages = req["input"].as_array().ok_or(Block::Client)?;
        let [base, dev, env, user] = messages.as_slice() else {
            return Err(Block::Client);
        };
        let developer = content(dev, "developer", 3)?;
        let context = content(env, "user", 1)?[0];
        let expected = match instr.skill {
            Some(skill) => format!("{} {skill}", instr.developer),
            None => instr.developer.to_owned(),
        };
        if req["model"] != FIXTURE_REVISION {
            return Err(Block::Model);
        }
        if launch.root.is_empty()
            || launch.utc_date.is_empty()
            || req["stream"] != true
            || req["store"] != false
            || req["text"]["format"] != schema()
            || req.get("instructions").is_some()
            || req.get("previous_response_id").is_some()
            || !pinned(
                &serde_json::to_vec(&req["tools"]).map_err(|_| Block::Client)?,
                CLIENT_TOOLS,
            )
            || content(base, "developer", 1)?[0] != instr.common
            || developer[0] != expected
            || content(user, "user", 1)?[0] != assignment
            || !pinned(
                developer[1].replace(launch.root, "<ROOT>").as_bytes(),
                SKILLS,
            )
            || !pinned(developer[2].as_bytes(), PERMISSIONS)
            || !pinned(
                context
                    .replace(launch.root, "<ROOT>")
                    .replace(launch.utc_date, "<DATE>")
                    .as_bytes(),
                ENVIRONMENT,
            )
        {
            return Err(Block::Client);
        }
        // Reconstruct from the review, never edit and relay the client's payload.
        let mut messages = Vec::new();
        for text in [Some(instr.common), Some(instr.developer), instr.skill]
            .into_iter()
            .flatten()
        {
            if text.trim().is_empty() || input::check_text(text).is_err() {
                return Err(Block::Client);
            }
            messages.push(json!({"role":"developer","content":text}));
        }
        input::check_text(assignment).map_err(|_| Block::Client)?;
        messages.push(json!({"role":"user","content":assignment}));
        let wire = serde_json::to_vec(&json!({
            "model":self.review.revision,"input":messages,"text":{"format":schema()},
            "tools":[],"tool_choice":"none","parallel_tool_calls":false,
            "stream":false,"store":false,"max_output_tokens":MAX_TOKENS
        }))
        .map_err(|_| Block::Client)?;
        if wire.len() > MAX_REQUEST {
            return Err(Block::Budget);
        }
        Ok(wire)
    }

    /// The callback performs exactly one bounded POST with redirects and retries
    /// disabled. No provisional output is released, even on a late cancellation.
    pub fn exchange(
        self,
        launch: Launch<'_>,
        raw: &[u8],
        mut active_scope: impl FnMut() -> Option<Digest>,
        post: impl FnOnce(&str, &[u8]) -> Result<(u16, Vec<u8>), Block>,
    ) -> Result<Receipt, Block> {
        let start = std::time::Instant::now();
        let wire = self.project(launch, raw)?;
        let valid = |active| {
            active == Some(self.scope)
                && start.elapsed().as_secs() < self.review.stage.resources.seconds
        };
        if !valid(active_scope()) {
            return Err(Block::Authority);
        }
        let (status, bytes) = post(ENDPOINT, &wire)?;
        if !valid(active_scope()) {
            return Err(Block::Authority);
        }
        if status != 200 {
            return Err(Block::Client);
        }
        let reply = decode(&bytes, MAX_REPLY)?;
        let receipt = self.validate(reply)?;
        if !valid(active_scope()) {
            return Err(Block::Authority);
        }
        Ok(receipt)
    }

    fn validate(&self, reply: Value) -> Result<Receipt, Block> {
        if reply["model"] != self.review.revision {
            return Err(Block::Model);
        }
        if reply["object"] != "response"
            || reply["status"] != "completed"
            || !reply["error"].is_null()
            || !reply["incomplete_details"].is_null()
            || reply["output"].as_array().map(Vec::len) != Some(1)
        {
            return Err(Block::Sequence);
        }
        let item = &reply["output"][0];
        if item["type"] != "message"
            || item["role"] != "assistant"
            || item["status"] != "completed"
            || item["content"].as_array().map(Vec::len) != Some(1)
            || item["content"][0]["type"] != "output_text"
        {
            return Err(Block::Client);
        }
        let body = item["content"][0]["text"].as_str().ok_or(Block::Schema)?;
        check_body(self.review, body)?;
        let usage: Usage =
            serde_json::from_value(reply["usage"].clone()).map_err(|_| Block::Budget)?;
        if usage.output_tokens == 0
            || usage.output_tokens > MAX_TOKENS
            || usage.input_tokens.checked_add(usage.output_tokens) != Some(usage.total_tokens)
        {
            return Err(Block::Budget);
        }
        Ok(Receipt {
            attempt: self.review.attempt,
            scope: self.scope,
            model: self.review.revision.into(),
            usage,
            body: body.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{Settings, Stage};

    fn stage() -> Stage {
        Stage {
            recipient: ENDPOINT.into(),
            agent: "codex-offline".into(),
            model: FIXTURE_REVISION.into(),
            ..Settings::default().execution
        }
    }

    fn instructions() -> Instructions<'static> {
        Instructions {
            common: "Common",
            developer: "Developer",
            skill: None,
        }
    }

    fn review(stage: &Stage) -> Review<'_> {
        Review {
            attempt: ActivityId::new().unwrap(),
            stage,
            revision: FIXTURE_REVISION,
            common: instructions().common_digest(),
            skill: None,
            input: Input::Execute {
                assignment: "Public prompt",
            },
            reserved: 0,
        }
    }

    #[test]
    fn only_the_reviewed_free_channel_and_exact_instructions_are_eligible() {
        for changed in [
            Stage {
                recipient: "other".into(),
                ..stage()
            },
            Stage {
                model: "fixture".into(),
                ..stage()
            },
            Stage {
                retries: 1,
                ..stage()
            },
            Stage {
                max_cost: Some(1),
                ..stage()
            },
            Stage {
                max_cost: None,
                ..stage()
            },
        ] {
            assert!(Transport::new(&review(&changed), instructions()).is_err());
        }
        let stage = stage();
        let review = review(&stage);
        for changed in [
            Instructions {
                developer: "other",
                ..instructions()
            },
            Instructions {
                skill: Some("extra"),
                ..instructions()
            },
        ] {
            assert!(Transport::new(&review, changed).is_err());
        }
    }

    #[test]
    fn ambiguous_and_oversized_frames_fail_before_post() {
        let stage = stage();
        let review = review(&stage);
        for bytes in [
            br#"{"model":"fixture","model":"fixture"}"#.to_vec(),
            vec![b' '; MAX_REQUEST + 1],
            vec![0xff],
            b"{}".to_vec(),
        ] {
            let result = Transport::new(&review, instructions()).unwrap().exchange(
                Launch {
                    root: "/tmp/fixture",
                    utc_date: "2026-01-01",
                },
                &bytes,
                || review.scope().ok(),
                |_, _| panic!("invalid input was sent"),
            );
            assert!(result.is_err());
        }
        assert_eq!(
            decode(&vec![b' '; MAX_REPLY + 1], MAX_REPLY),
            Err(Block::Budget)
        );
    }

    #[test]
    fn accept_only_a_single_complete_answer_with_consistent_usage() {
        let stage = stage();
        let review = review(&stage);
        let transport = Transport::new(&review, instructions()).unwrap();
        let valid = json!({
            "object":"response", "model":FIXTURE_REVISION, "status":"completed",
            "usage":{"input_tokens":2,"output_tokens":5,"total_tokens":7},
            "output":[{"type":"message","role":"assistant","status":"completed",
                "content":[{"type":"output_text","text":r#"{"stage":"execute","answer":"data"}"#}]}]
        });
        assert!(transport.validate(valid.clone()).is_ok());
        for (path, value) in [
            ("/usage", Value::Null),
            ("/usage/total_tokens", json!(8)),
            ("/usage/input_tokens", json!(u64::MAX)),
            ("/output/0/role", json!("user")),
            (
                "/output/0/content/0/text",
                json!(r#"{"stage":"execute","answer":"a","answer":"b"}"#),
            ),
        ] {
            let mut reply = valid.clone();
            *reply.pointer_mut(path).unwrap() = value;
            assert!(transport.validate(reply).is_err(), "{path}");
        }
        let mut reply = valid.clone();
        reply["error"] = json!({"code":"failure"});
        assert!(transport.validate(reply).is_err());
        let mut reply = valid;
        reply["output"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"function_call"}));
        assert!(transport.validate(reply).is_err());
    }
}
