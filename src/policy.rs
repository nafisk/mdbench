//! Explicit operation and disclosure bounds. A review ID by itself grants nothing.
pub mod grant;
pub mod ledger;
pub mod settlement;
use crate::{identity::Digest, plan::Candidate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resources {
    pub seconds: u64,
    pub memory_bytes: u64,
    pub processes: u32,
    pub storage_bytes: u64,
    pub output_bytes: u64,
}
impl Resources {
    pub fn valid(&self) -> bool {
        self.seconds > 0
            && self.memory_bytes > 0
            && self.processes > 0
            && self.storage_bytes > 0
            && self.output_bytes > 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub recipient: String,
    pub agent: String,
    pub model: String,
    pub retries: u32,
    pub max_cost: Option<u64>,
    pub resources: Resources,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Answer,
    Patch,
    PublicChecks,
    VerifierSummary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    pub producer: String,
    pub recipient: String,
    pub model: String,
    pub fields: BTreeSet<Field>,
    pub redaction: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub execution: Stage,
    pub judge: Option<Stage>,
    pub projection: Option<Projection>,
    pub budget: u64,
    pub aggregate: Resources,
    pub privileges: BTreeSet<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            execution: Stage {
                recipient: "local".into(),
                agent: "recorded-v1".into(),
                model: "simulation-v1".into(),
                retries: 0,
                max_cost: Some(0),
                resources: Resources {
                    seconds: 30,
                    memory_bytes: 64 << 20,
                    processes: 1,
                    storage_bytes: 8 << 20,
                    output_bytes: 1 << 20,
                },
            },
            judge: None,
            projection: None,
            budget: 0,
            privileges: BTreeSet::new(),
            aggregate: Resources {
                seconds: 600,
                memory_bytes: 512 << 20,
                processes: 8,
                storage_bytes: 256 << 20,
                output_bytes: 32 << 20,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Estimate {
    pub execution_attempts: usize,
    pub judge_attempts: usize,
    pub budget: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denial {
    InvalidScope,
    Overflow,
    Stale,
    Revoked,
    Expired,
    InsufficientBudget,
}

impl Settings {
    pub fn estimate(&self, candidate: &Candidate, judged_cases: usize) -> Result<Estimate, Denial> {
        let stage_ok = |s: &Stage| {
            s.resources.valid()
                && [&s.recipient, &s.agent, &s.model]
                    .iter()
                    .all(|v| !v.trim().is_empty())
        };
        if !self.aggregate.valid()
            || !stage_ok(&self.execution)
            || judged_cases > candidate.members().len()
        {
            return Err(Denial::InvalidScope);
        }
        let attempts = |n: usize, retries: u32| {
            let limit = (retries as usize).checked_add(1).ok_or(Denial::Overflow)?;
            n.checked_mul(limit).ok_or(Denial::Overflow)
        };
        let execution_attempts = attempts(candidate.slots(), self.execution.retries)?;
        let judge_attempts = match (&self.judge, &self.projection) {
            (None, None) if judged_cases == 0 => 0,
            (Some(judge), Some(p))
                if judged_cases > 0
                    && stage_ok(judge)
                    && p.producer == "execution"
                    && p.recipient == judge.recipient
                    && p.model == judge.model
                    && !p.fields.is_empty()
                    && p.redaction == "public-v1"
                    && p.bytes > 0
                    && p.bytes <= self.execution.resources.output_bytes =>
            {
                let repetitions = candidate.slots() / candidate.members().len();
                attempts(judged_cases * repetitions, judge.retries)?
            }
            _ => return Err(Denial::InvalidScope),
        };
        Ok(Estimate {
            execution_attempts,
            judge_attempts,
            budget: self.budget,
        })
    }
}

/// Loaded separately from the operator ledger at admission. Never copied from a plan.
pub struct Scope {
    pub plan: Digest,
    pub expires_at: i64,
    pub revoked: bool,
    pub ceiling: u64,
}

impl Scope {
    pub fn check(
        &self,
        approval: Digest,
        current: Digest,
        budget: u64,
        now: i64,
    ) -> Result<(), Denial> {
        if approval != current || self.plan != current {
            return Err(Denial::Stale);
        }
        if self.revoked {
            return Err(Denial::Revoked);
        }
        if now >= self.expires_at {
            return Err(Denial::Expired);
        }
        if budget > self.ceiling {
            return Err(Denial::InsufficientBudget);
        }
        Ok(())
    }
}

/// The restricted side may request only the one plan selected by the operator.
/// This parser confers no authority, accepts no paths or grant IDs and does
/// not infer process separation from environment variables.
pub fn check_job_request(bytes: &[u8], approved: Digest) -> Result<(), Denial> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct JobRequest {
        schema: u8,
        plan: Digest,
    }
    if bytes.len() > 256 || bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err(Denial::InvalidScope);
    }
    let job: JobRequest = serde_json::from_slice(bytes).map_err(|_| Denial::InvalidScope)?;
    if job.schema != 1 || job.plan != approved {
        return Err(Denial::InvalidScope);
    }
    Ok(())
}
