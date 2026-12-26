//! The offline adapter receives one owned input projection. Its answer is inert text.
use crate::{
    evidence::{self, Artifact, Kind, Scope, State},
    identity::{ActivityId, Digest},
    input::Root,
    pack::Pack,
    plan::Condition,
    policy::ledger::{self, Phase, Request},
    store::{self, Store},
    verify::{self, Grade, Observations},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const ANSWERS: &str = include_str!("../tests/fixtures/recorded/answers.json");
const OBSERVATIONS: &str = include_str!("../tests/fixtures/recorded/observations.json");
pub(crate) fn bundled_revision() -> Digest {
    "f5ab9575616fd68b3f5470e02e7be292057da502f97f6c94ee355c989488ec54"
        .parse()
        .expect("bundled revision")
}

pub(crate) fn supports(review: &crate::plan::review::Review) -> bool {
    let candidate = &review.candidate;
    let stage = &review.settings.execution;
    candidate.simulated()
        && candidate.label() != crate::draft::Label::Modified
        && candidate.source().revision == bundled_revision()
        && stage.recipient == "local"
        && stage.agent == "recorded-v1"
        && stage.model == "simulation-v1"
        && stage.max_cost == Some(0)
        && review.settings.judge.is_none()
        && review.settings.privileges.is_empty()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Store(store::Error),
    Admission(ledger::Error),
    Evidence(evidence::Error),
    Unsupported,
    Stale,
}
type Result<T> = std::result::Result<T, Error>;
impl From<store::Error> for Error {
    fn from(e: store::Error) -> Self {
        Self::Store(e)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Store(e.into())
    }
}
impl From<ledger::Error> for Error {
    fn from(e: ledger::Error) -> Self {
        Self::Admission(e)
    }
}
impl From<evidence::Error> for Error {
    fn from(e: evidence::Error) -> Self {
        Self::Evidence(e)
    }
}

#[derive(Serialize)]
struct Context {
    simulated: bool,
    case: String,
    inputs: BTreeMap<String, String>,
    instructions: BTreeMap<String, String>,
}

impl Context {
    fn digest(&self) -> Digest {
        let files = |values: &BTreeMap<String, String>| {
            Digest::record(
                "files",
                &values
                    .iter()
                    .map(|(name, body)| (name.clone(), Digest::bytes(body.as_bytes())))
                    .collect(),
            )
        };
        Digest::record(
            "simulated-input/v1",
            &BTreeMap::from([
                ("case".into(), Digest::text(&self.case)),
                ("inputs".into(), files(&self.inputs)),
                ("instructions".into(), files(&self.instructions)),
            ]),
        )
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub simulated: bool,
    pub scope: Scope,
    pub answer: Digest,
    pub evidence: Option<Digest>,
    pub capture: State,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation: Option<State>,
    pub grade: Option<Grade>,
}

fn fixture<T: serde::de::DeserializeOwned>(data: &str, case: &str) -> Result<T> {
    if !evidence::structured::unique(data) {
        return Err(Error::Unsupported);
    }
    let entries: serde_json::Value = serde_json::from_str(data).map_err(|_| Error::Unsupported)?;
    serde_json::from_value(entries.get(case).ok_or(Error::Unsupported)?.clone())
        .map_err(|_| Error::Unsupported)
}

fn assess(pack: &Pack, case_id: &str, observations: &Observations) -> Result<Grade> {
    let case = pack
        .manifest()
        .cases
        .iter()
        .find(|c| c.id == case_id)
        .ok_or(Error::Unsupported)?;
    let controls = pack.recording(case_id).map_err(|_| Error::Unsupported)?;
    verify::recorded(case, &controls, observations).ok_or(Error::Unsupported)
}

impl Store {
    fn context(
        &self,
        request: &Request,
        revision: Digest,
        condition: Condition,
        local: Option<&Root>,
    ) -> Result<Context> {
        let instructions = match condition {
            Condition::Skill(_) => self
                .reviewed_files(request.plan)
                .map_err(|_| Error::Stale)?,
            Condition::WithoutSkill => BTreeMap::new(),
        };
        let inputs = self.pinned_case(revision, &request.case, local)?;
        let verified = self.pinned_pack(revision, local)?;
        let public = verified.public_files(&request.case).ok_or(Error::Stale)?;
        if inputs.len() != public.len()
            || public
                .iter()
                .any(|(path, value)| inputs.get(*path).map(String::as_str) != Some(*value))
        {
            return Err(Error::Stale);
        }
        Ok(Context {
            simulated: true,
            case: request.case.clone(),
            inputs,
            instructions,
        })
    }

    pub fn recorded_trial(
        &mut self,
        request: &Request,
        job: ActivityId,
        trial: ActivityId,
    ) -> Result<Outcome> {
        self.play(request, Scope { job, trial }, ANSWERS, OBSERVATIONS)
    }

    fn play(
        &mut self,
        request: &Request,
        scope: Scope,
        answers: &str,
        observations: &str,
    ) -> Result<Outcome> {
        let result = self.try_play(request, scope, answers, observations);
        if result.is_err() {
            // Only the original owner can release an attempt that provably never crossed handoff.
            let tx = self.write()?;
            tx.execute(
                "UPDATE stage_attempts SET state='released',charged=0
                WHERE id=?1 AND owner=?2 AND request_key=?3 AND run_id=?4 AND grant_id=?5
                  AND case_id=?6 AND repetition=?7 AND stage='execution' AND state='reserved'",
                params![
                    scope.job.to_string(),
                    request.owner.to_string(),
                    request.key.to_string(),
                    request.run.to_string(),
                    request.grant.to_string(),
                    request.case,
                    request.repetition as i64
                ],
            )?;
            tx.commit()?;
        }
        result
    }

    fn try_play(
        &mut self,
        request: &Request,
        scope: Scope,
        answers: &str,
        observations: &str,
    ) -> Result<Outcome> {
        let tx = self.immediate()?;
        let review = self.authorize_stage(request, None, ledger::now()?)?;
        let candidate = &review.candidate;
        let revision = candidate.source().revision;
        let stage = &review.settings.execution;
        if request.phase != Phase::Execution || !supports(&review) {
            return Err(Error::Unsupported);
        }
        let condition = candidate.conditions()[request.condition];
        let context = self.context(request, revision, condition, None)?;
        let input = context.digest();
        let limit =
            usize::try_from(stage.resources.output_bytes).map_err(|_| Error::Unsupported)?;
        let job = scope.job.to_string();
        let trial = scope.trial.to_string();
        let run = request.run.to_string();
        let repetition = i64::try_from(request.repetition).map_err(|_| Error::Stale)?;
        tx.execute(
            "INSERT INTO trial_bindings VALUES(?1,?2,?3,?4) ON CONFLICT DO NOTHING",
            params![trial, run, request.case, repetition],
        )?;
        let bound:bool=tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM trial_bindings WHERE trial=?1 AND run_id=?2 AND case_id=?3 AND repetition=?4)",
            params![trial,run,request.case,repetition],|r|r.get(0))?;
        if !bound {
            return Err(Error::Stale);
        }
        let changed = tx.execute(
            "UPDATE stage_attempts SET state='sent'
             WHERE id=?1 AND owner=?2 AND request_key=?3 AND grant_id=?4 AND run_id=?5
               AND case_id=?6 AND repetition=?7 AND stage='execution' AND state='reserved'
               AND EXISTS(SELECT 1 FROM run_bindings WHERE run_id=?5 AND plan=?8 AND condition=?9)",
            params![
                job,
                request.owner.to_string(),
                request.key.to_string(),
                request.grant.to_string(),
                request.run.to_string(),
                request.case,
                request.repetition as i64,
                request.plan.to_string(),
                request.condition as i64
            ],
        )?;
        if changed != 1 {
            return Err(Error::Stale);
        }
        tx.commit()?;

        // The sample answer has no access to verification inputs or other trials.
        let answer = fixture::<String>(answers, &context.case).ok();
        let artifact = Artifact::patch(scope, answer.as_deref(), limit);
        drop(context);
        let tx = self.write()?;
        let answer_id = evidence::save(&tx, &artifact)?;
        tx.execute(
            "INSERT INTO trial_outputs VALUES(?1,?2,?3,?4,1)",
            params![
                job,
                scope.trial.to_string(),
                input.to_string(),
                answer_id.to_string()
            ],
        )?;
        tx.commit()?;

        let mut outcome = Outcome {
            simulated: true,
            scope,
            answer: answer_id,
            evidence: None,
            capture: artifact.state(),
            observation: None,
            grade: None,
        };
        if artifact.state() == State::Complete {
            let saved = self.required(scope, answer_id, Kind::Patch)?;
            let raw = fixture::<serde_json::Value>(observations, &request.case)
                .map(|v| v.to_string())
                .unwrap_or_default();
            let observation = Artifact::verifier(scope, &raw, limit);
            let observation_id = self.retain(&observation)?;
            outcome.evidence = Some(observation_id);
            outcome.observation = Some(observation.state());
            if observation.state() == State::Complete {
                let text = self.required(scope, observation_id, Kind::Observation)?;
                if let Ok(values) = serde_json::from_str::<Observations>(&text)
                    && values.simulated
                    && values.answer == Digest::bytes(saved.as_bytes())
                {
                    let pack = self.pinned_pack(revision, None)?;
                    outcome.grade = assess(&pack, &request.case, &values).ok();
                }
            }
        }
        let tx = self.write()?;
        let document = store::encode(&outcome)?;
        let digest = Digest::document(document.as_bytes());
        tx.execute(
            "INSERT INTO trial_grades VALUES(?1,?2,?3,?4)",
            params![
                job,
                outcome.evidence.map(|id| id.to_string()),
                document,
                digest.to_string()
            ],
        )?;
        use crate::policy::settlement::{Disposition, Settlement, settle};
        let disposition = match (outcome.grade.as_ref(), outcome.capture, outcome.observation) {
            (Some(_), _, _) => Disposition::Accepted(digest),
            (_, State::Truncated, _) | (_, _, Some(State::Truncated)) => Disposition::Limit,
            (_, State::Missing, _) | (_, _, Some(State::Missing)) => Disposition::Missing,
            _ => Disposition::Malformed,
        };
        settle(
            &tx,
            Settlement {
                job: scope.job,
                owner: request.owner,
                charge: 0,
                receipt: Digest::text(&format!("recorded/v1/{job}")),
                disposition,
            },
        )?;
        tx.commit()?;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests;
