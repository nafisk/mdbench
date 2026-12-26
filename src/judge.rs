//! Offline semantic ratings. The judge never computes a score.
use crate::{
    identity::Digest,
    policy::{Field, Projection, Settings},
};
pub const SOURCE: &str = "mdbench/cli-judged";
pub(crate) fn revision() -> Digest {
    "2ba83d60d8b6950ed6c7369dc99ab7536ed4f43c0fdef3a5c80f5034d3d3de9b"
        .parse()
        .expect("recorded judge revision")
}

pub fn defaults() -> Settings {
    let mut settings = Settings::default();
    let mut judge = settings.execution.clone();
    judge.agent = "recorded-judge-v1".into();
    judge.model = "simulation-judge-v1".into();
    settings.projection = Some(Projection {
        producer: "execution".into(),
        recipient: judge.recipient.clone(),
        model: judge.model.clone(),
        fields: [Field::Patch, Field::PublicChecks].into(),
        redaction: "public-v1".into(),
        bytes: 16384,
    });
    settings.judge = Some(judge);
    settings
}

#[cfg(test)]
#[test]
fn judged_sample_is_pinned() {
    let root = crate::input::Root::open(
        &std::path::Path::new("packs/cli-maintenance")
            .canonicalize()
            .unwrap(),
    )
    .unwrap();
    let pack = crate::pack::Pack::load(&root, None)
        .unwrap()
        .judged_sample()
        .unwrap();
    assert_eq!(pack.revision().to_string(), revision().to_string());
}

use crate::{
    evidence::{Kind, Scope, structured},
    identity::ActivityId,
    pack::{Case, CheckKind},
    policy::{
        ledger::{self, Phase, Request},
        settlement::{Disposition, Settlement, settle},
    },
    run::Control,
    runtime::{Error, Outcome},
    store::{self, Store},
    verify::{self, Decision},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

pub(crate) fn recorded_identity(judge: &crate::policy::Stage) -> bool {
    judge.recipient == "local"
        && judge.agent == "recorded-judge-v1"
        && matches!(
            judge.model.as_str(),
            "simulation-judge-v1" | "simulation-judge-v2"
        )
}

pub(crate) fn supported(review: &crate::plan::review::Review) -> bool {
    let settings = &review.settings;
    if review.judged.is_empty() {
        return settings.judge.is_none() && settings.projection.is_none();
    }
    let (Some(judge), Some(policy)) = (&settings.judge, &settings.projection) else {
        return false;
    };
    recorded_identity(judge)
        && judge.max_cost == Some(0)
        && policy.fields == [Field::Patch, Field::PublicChecks].into()
        && judge.resources == settings.execution.resources
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rating {
    pub criterion: String,
    pub met: bool,
    pub reason: String,
    pub quote: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    schema: u32,
    ratings: Vec<Rating>,
}

fn validate(text: &str, case: &Case, answer: &str) -> Option<BTreeMap<String, Rating>> {
    if !structured::unique(text) {
        return None;
    }
    let response: Response = serde_json::from_str(text).ok()?;
    if response.schema != 1 {
        return None;
    }
    let expected: BTreeSet<_> = case
        .checks
        .iter()
        .filter(|c| matches!(c.kind, CheckKind::Judged | CheckKind::Combined))
        .map(|c| c.id.as_str())
        .collect();
    checked_ratings(response.ratings, &expected, answer)
}

pub(crate) fn checked_ratings(
    input: Vec<Rating>,
    expected: &BTreeSet<&str>,
    answer: &str,
) -> Option<BTreeMap<String, Rating>> {
    if expected.is_empty() || input.len() != expected.len() {
        return None;
    }
    let mut ratings = BTreeMap::new();
    for rating in input {
        if !expected.contains(rating.criterion.as_str())
            || rating.reason.trim().is_empty()
            || rating.quote.trim().is_empty()
            || !answer.contains(&rating.quote)
            || store::encode(&rating).is_err()
            || ratings.insert(rating.criterion.clone(), rating).is_some()
        {
            return None;
        }
    }
    Some(ratings)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Findings {
    pub outcome: Outcome,
    pub decisions: Vec<Decision>,
}

type Result<T> = std::result::Result<T, Error>;

// Each call accepts one bounded projection. No runner, files or past judgments.
fn recorded(model: &str, input: &str) -> Option<&'static str> {
    let fields: BTreeMap<Field, serde_json::Value> = serde_json::from_str(input).ok()?;
    if fields.len() != 2
        || fields.get(&Field::PublicChecks)?.as_array()?.len() != 2
        || !fields
            .get(&Field::Patch)?
            .as_str()?
            .contains("if selected and value != selected:")
    {
        return None;
    }
    match model {
        "simulation-judge-v1" => Some(include_str!("../tests/fixtures/recorded/judgment.json")),
        "simulation-judge-v2" => Some(include_str!("../tests/fixtures/recorded/judgment-v2.json")),
        _ => None,
    }
}

impl Store {
    pub(crate) fn deferred_findings(
        &self,
        job: ActivityId,
        trial: ActivityId,
    ) -> Result<Option<Findings>> {
        let row:Option<(String,String,String)>=self.db.query_row(
            "SELECT f.document,f.digest,o.answer FROM trial_findings f JOIN trial_outputs o USING(job)
             WHERE f.job=?1 AND o.trial=?2",params![job.to_string(),trial.to_string()],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let Some((body, digest, answer)) = row else {
            return Ok(None);
        };
        let result: Findings = store::decode(&body)?;
        let scope = Scope { job, trial };
        if Digest::document(body.as_bytes()).to_string() != digest
            || result.outcome.scope != scope
            || result.outcome.answer.to_string() != answer
            || result.outcome.grade.is_some()
        {
            return Err(Error::Stale);
        }
        self.required(scope, result.outcome.answer, Kind::Patch)?;
        self.required(
            scope,
            result.outcome.evidence.ok_or(Error::Stale)?,
            Kind::Observation,
        )?;
        Ok(Some(result))
    }

    pub(crate) fn judge_saved(
        &mut self,
        execution: &Request,
        mut findings: Findings,
        control: Control<'_>,
    ) -> Result<Outcome> {
        let start = Instant::now();
        let request = Request {
            phase: Phase::Judging,
            key: ActivityId::new().map_err(|_| store::Error::Io)?,
            ..execution.clone()
        };
        let review = self.authorize_stage(&request, None, ledger::now()?)?;
        let judge = review.settings.judge.as_ref().ok_or(Error::Unsupported)?;
        let policy = review
            .settings
            .projection
            .as_ref()
            .ok_or(Error::Unsupported)?;
        let manifest = self.grading_manifest(&review)?;
        let case = manifest
            .cases
            .iter()
            .find(|c| c.id == request.case)
            .ok_or(Error::Stale)?;
        let outcome = &mut findings.outcome;
        let source = outcome.scope;
        let answer = self.required(source, outcome.answer, Kind::Patch)?;
        if control.cancelled() {
            return Err(Error::Stopped("Stopped by user."));
        }
        let job = self.reserve(&request, None)?.id;
        let packet = self.judge_packet(&request, job, policy)?;
        let response = recorded(&judge.model, packet.payload()).unwrap_or_default();
        let limited = response.len() as u64 > judge.resources.output_bytes;
        let ratings = if !limited && packet.source == source && packet.answer == outcome.answer {
            validate(response, case, &answer)
        } else {
            None
        };
        let tx = self.immediate()?;
        let stopped = control.cancelled()
            || review
                .regrade
                .as_ref()
                .is_some_and(|spec| self.check_regrade_input(spec, job).is_err())
            || control.expired(review.settings.aggregate.seconds)
            || start.elapsed().as_secs() >= judge.resources.seconds
            || self
                .authorize_stage(&request, None, ledger::now()?)
                .is_err();
        let mut disposition = if limited {
            Disposition::Limit
        } else {
            Disposition::Malformed
        };
        if stopped {
            disposition = Disposition::Cancelled;
        } else if let Some(ratings) = ratings {
            outcome.grade = verify::apply(case, findings.decisions, &ratings);
            if outcome.grade.is_some() {
                let grade = store::encode(outcome)?;
                let digest = Digest::document(grade.as_bytes());
                tx.execute(
                    "INSERT INTO judgments VALUES(?1,?2,?3,?4)",
                    params![
                        job.to_string(),
                        source.job.to_string(),
                        response,
                        Digest::document(response.as_bytes()).to_string()
                    ],
                )?;
                if let Some(spec) = &review.regrade {
                    tx.execute(
                        "INSERT INTO revised_grades VALUES(?1,?2,?3,?4,?5)",
                        params![
                            spec.id.to_string(),
                            source.job.to_string(),
                            job.to_string(),
                            grade,
                            digest.to_string()
                        ],
                    )?;
                } else {
                    tx.execute(
                        "INSERT INTO trial_grades VALUES(?1,?2,?3,?4)",
                        params![
                            source.job.to_string(),
                            outcome.evidence.map(|id| id.to_string()),
                            grade,
                            digest.to_string()
                        ],
                    )?;
                }
                disposition = Disposition::Accepted(digest);
            }
        }
        settle(
            &tx,
            Settlement {
                job,
                owner: request.owner,
                charge: 0,
                receipt: Digest::text(&format!("recorded-judge/v1/{job}")),
                disposition,
            },
        )?;
        store::commit_authority(tx)?;
        if stopped {
            return Err(Error::Stopped("Grading stopped."));
        }
        Ok(findings.outcome)
    }
}

#[cfg(test)]
mod tests;
