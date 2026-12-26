//! The offline adapter receives one owned input projection. Its answer is inert text.
pub mod codex;
pub(crate) mod oci;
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
use crate::{
    policy::settlement::{Disposition, Settlement, settle},
    run::{Control, interrupt_owner},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::atomic::AtomicBool, time::Instant};

const ANSWERS: &str = include_str!("../tests/fixtures/recorded/answers.json");
const OBSERVATIONS: &str = include_str!("../tests/fixtures/recorded/observations.json");
const EXTRA_ANSWERS: &str = include_str!("../tests/fixtures/recorded/authoring-answers.json");
const EXTRA_OBSERVATIONS: &str =
    include_str!("../tests/fixtures/recorded/authoring-observations.json");

pub(crate) fn bundled_revision() -> Digest {
    "f5ab9575616fd68b3f5470e02e7be292057da502f97f6c94ee355c989488ec54"
        .parse()
        .expect("bundled revision")
}

pub(crate) fn recorded_identity(stage: &crate::policy::Stage) -> bool {
    stage.recipient == "local" && stage.agent == "recorded-v1" && stage.model == "simulation-v1"
}

pub(crate) fn supports(review: &crate::plan::review::Review) -> bool {
    let candidate = &review.candidate;
    let stage = &review.settings.execution;
    candidate.simulated()
        && (review.pilot.is_none() || candidate.policy() == &crate::metrics::Policy::TenPoint)
        && candidate.label() != crate::draft::Label::Modified
        && ((candidate.source().revision == bundled_revision() && review.settings.judge.is_none())
            || (candidate.source().revision == crate::author::pool_revision()
                && review.settings.judge.is_none()
                && review.authoring.is_some())
            || (candidate.source().revision == crate::judge::revision()
                && crate::judge::supported(review)))
        && recorded_identity(stage)
        && review.settings.budget == 0
        && stage.max_cost == Some(0)
        && review.settings.privileges.is_empty()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Store(store::Error),
    Admission(ledger::Error),
    Evidence(evidence::Error),
    Stopped(&'static str),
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

// Supplemental data is only eligible for this exact, immutable release.
// A new pack reusing the same case name never inherits these observations.
fn playback_data<T: serde::de::DeserializeOwned>(
    revision: Digest,
    case: &str,
    base: &str,
    supplement: &str,
) -> Result<T> {
    match fixture(base, case) {
        Err(_) if revision == crate::author::pool_revision() => fixture(supplement, case),
        entry => entry,
    }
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

struct Playback<'a> {
    handoff: Option<std::sync::mpsc::Sender<()>>,
    produce: &'a dyn Fn(Digest, &Context) -> Option<String>,
    observations: &'a str,
    control: Control<'a>,
    started: Instant,
}

impl Store {
    // Called while holding the writer lock at every durable boundary. The
    // adapter owns no external process. It stops at the next checkpoint.
    fn checkpoint(
        &self,
        request: &Request,
        scope: Scope,
        play: &Playback<'_>,
        review: &crate::plan::review::Review,
        sent: bool,
    ) -> Result<()> {
        let now = ledger::now()?;
        let reserved: i64 = self.db.query_row(
            "SELECT reserved_at FROM stage_attempts WHERE id=?1 AND owner=?2 AND request_key=?3
             UNION ALL SELECT started FROM grade_recoveries WHERE job=?1 AND owner=?2",
            params![
                scope.job.to_string(),
                request.owner.to_string(),
                request.key.to_string()
            ],
            |r| r.get(0),
        )?;
        let stage = review.settings.execution.resources.seconds;
        let reason = if play.control.cancelled() {
            "Stopped by user."
        } else if play.control.expired(review.settings.aggregate.seconds) {
            "Aggregate time limit exceeded."
        } else if play.started.elapsed().as_secs() >= stage
            || now.saturating_sub(reserved).max(0) as u64 >= stage
        {
            "Trial time limit exceeded."
        } else if self.check_owner(request).is_err() {
            "Run stopped."
        } else if self
            .authority(request)?
            .check(request.approval, request.plan, review.settings.budget, now)
            .is_err()
        {
            "Grant revoked or expired."
        } else if sent && self.authorize_stage(request, None, now).is_err() {
            "Case quarantined or no longer available."
        } else {
            return Ok(());
        };
        Err(Error::Stopped(reason))
    }

    fn context(
        &self,
        request: &Request,
        revision: Digest,
        condition: Condition,
        local: Option<&Root>,
    ) -> Result<Context> {
        let instructions = match condition {
            Condition::Skill(pin) => self
                .condition_files(request.plan, pin)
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
        let flag = AtomicBool::new(false);
        let started = Instant::now();
        self.controlled_play(
            request,
            scope,
            Playback {
                handoff: None,
                produce: &|revision, context| {
                    playback_data(revision, &context.case, answers, EXTRA_ANSWERS).ok()
                },
                observations,
                started,
                control: Control {
                    interrupt: &flag,
                    started,
                },
            },
        )
    }

    pub(crate) fn play_until(
        &mut self,
        request: &Request,
        job: ActivityId,
        trial: ActivityId,
        control: Control<'_>,
        handoff: Option<std::sync::mpsc::Sender<()>>,
    ) -> Result<Outcome> {
        self.controlled_play(
            request,
            Scope { job, trial },
            Playback {
                handoff,
                produce: &|revision, context| {
                    playback_data(revision, &context.case, ANSWERS, EXTRA_ANSWERS).ok()
                },
                observations: OBSERVATIONS,
                control,
                started: Instant::now(),
            },
        )
    }

    fn controlled_play(
        &mut self,
        request: &Request,
        scope: Scope,
        play: Playback<'_>,
    ) -> Result<Outcome> {
        let result = self.try_play(request, scope, &play);
        if result.is_err() {
            // Only the original owner can release an attempt that provably never crossed handoff.
            let tx = self.write()?;
            if let Err(Error::Stopped(reason)) = &result {
                let owner = request.owner.to_string();
                interrupt_owner(&tx, &owner, reason, play.control.cancelled())?;
                // A recorded playback is known to cost zero even after handoff.
                let sent:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM stage_attempts
                    WHERE id=?1 AND owner=?2 AND request_key=?3 AND state IN ('sent','unresolved'))",
                    params![scope.job.to_string(),owner,request.key.to_string()],|r| r.get(0))?;
                if sent {
                    settle(
                        &tx,
                        Settlement {
                            job: scope.job,
                            owner: request.owner,
                            charge: 0,
                            receipt: Digest::text(&format!("recorded/v1/{}", scope.job)),
                            disposition: Disposition::Cancelled,
                        },
                    )?;
                }
            }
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
            store::commit_authority(tx)?;
        }
        result
    }

    fn try_play(
        &mut self,
        request: &Request,
        scope: Scope,
        play: &Playback<'_>,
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
        self.checkpoint(request, scope, play, &review, false)?;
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
        #[cfg(test)]
        crate::run::recovery::tests::crash("before");
        store::commit_authority(tx)?;
        #[cfg(test)]
        crate::run::recovery::tests::crash("committed");
        if let Some(started) = &play.handoff {
            let _ = started.send(());
        }

        // The sample answer has no access to verification inputs or other trials.
        let answer = (play.produce)(revision, &context);
        let artifact = Artifact::patch(scope, answer.as_deref(), limit);
        drop(context);
        #[cfg(test)]
        crate::run::recovery::tests::crash("sent");
        let tx = self.immediate()?;
        self.checkpoint(request, scope, play, &review, true)?;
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
        store::commit_authority(tx)?;

        #[cfg(test)]
        crate::run::recovery::tests::crash("saved");
        let outcome = Outcome {
            simulated: true,
            scope,
            answer: answer_id,
            evidence: None,
            capture: artifact.state(),
            observation: None,
            grade: None,
        };
        self.grade_saved(request, play, &review, outcome, false)
    }

    pub(crate) fn resume_grade(
        &self,
        request: &Request,
        job: ActivityId,
        trial: ActivityId,
        control: Control<'_>,
    ) -> Result<Outcome> {
        let play = Playback {
            handoff: None,
            produce: &|_, _| None,
            observations: OBSERVATIONS,
            control,
            started: Instant::now(),
        };
        let tx = self.immediate()?;
        let at = ledger::now()?;
        let review = self.authorize_stage(request, None, at)?;
        if !supports(&review) || request.phase != Phase::Execution {
            return Err(Error::Unsupported);
        }
        let scope = Scope { job, trial };
        let (answer,input):(String,String)=tx.query_row(
            "SELECT o.answer,o.input_digest FROM trial_outputs o JOIN stage_attempts a ON a.id=o.job
            JOIN trial_bindings t ON t.trial=o.trial JOIN attempt_receipts c ON c.job=a.id
            WHERE o.job=?1 AND o.trial=?2 AND a.run_id=?3 AND a.case_id=?4 AND a.repetition=?5
            AND t.run_id=a.run_id AND t.case_id=a.case_id AND t.repetition=a.repetition AND a.stage='execution'
            AND o.simulated=1 AND a.charged=0 AND a.state IN ('failed','completed')
            AND NOT EXISTS(SELECT 1 FROM trial_grades WHERE job=o.job)",
            params![job.to_string(),trial.to_string(),request.run.to_string(),request.case,request.repetition as i64],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let answer = answer.parse().map_err(|_| Error::Stale)?;
        let context = self.context(
            request,
            review.candidate.source().revision,
            review.candidate.conditions()[request.condition],
            None,
        )?;
        if context.digest().to_string() != input {
            return Err(Error::Stale);
        }
        self.required(scope, answer, Kind::Patch)?;
        tx.execute(
            "INSERT INTO grade_recoveries VALUES(?1,?2,?3)",
            params![job.to_string(), request.owner.to_string(), at],
        )?;
        self.checkpoint(request, scope, &play, &review, true)?;
        store::commit_authority(tx)?;
        let outcome = Outcome {
            simulated: true,
            scope,
            answer,
            evidence: None,
            capture: State::Complete,
            observation: None,
            grade: None,
        };
        self.grade_saved(request, &play, &review, outcome, true)
    }

    fn grade_saved(
        &self,
        request: &Request,
        play: &Playback<'_>,
        review: &crate::plan::review::Review,
        mut outcome: Outcome,
        resumed: bool,
    ) -> Result<Outcome> {
        let scope = outcome.scope;
        let job = scope.job.to_string();
        let answer_id = outcome.answer;
        let revision = review.candidate.source().revision;
        let limit = usize::try_from(review.settings.execution.resources.output_bytes)
            .map_err(|_| Error::Unsupported)?;
        if outcome.capture == State::Complete {
            let saved = self.required(scope, answer_id, Kind::Patch)?;
            let raw = playback_data::<serde_json::Value>(
                revision,
                &request.case,
                play.observations,
                EXTRA_OBSERVATIONS,
            )
            .map(|v| v.to_string())
            .unwrap_or_default();
            let observation = Artifact::verifier(scope, &raw, limit.saturating_sub(saved.len()));
            let tx = self.immediate()?;
            self.checkpoint(request, scope, play, review, true)?;
            let observation_id = evidence::save(&tx, &observation)?;
            store::commit_authority(tx)?;
            outcome.evidence = Some(observation_id);
            outcome.observation = Some(observation.state());
            if observation.state() == State::Complete {
                let text = self.required(scope, observation_id, Kind::Observation)?;
                if let Ok(values) = serde_json::from_str::<Observations>(&text)
                    && values.simulated
                    && values.answer == Digest::bytes(saved.as_bytes())
                {
                    let pack = self.pinned_pack(revision, None)?;
                    if review.judged.contains(&request.case) {
                        let case = pack
                            .manifest()
                            .cases
                            .iter()
                            .find(|c| c.id == request.case)
                            .ok_or(Error::Stale)?;
                        let recording = pack.recording(&request.case).map_err(|_| Error::Stale)?;
                        let decisions = verify::findings(case, &recording, &values)
                            .ok_or(Error::Unsupported)?;
                        let tx = self.immediate()?;
                        self.checkpoint(request, scope, play, review, true)?;
                        let saved = crate::judge::Findings { outcome, decisions };
                        let body = store::encode(&saved)?;
                        let digest = Digest::document(body.as_bytes());
                        tx.execute(
                            "INSERT INTO trial_findings VALUES(?1,?2,?3)",
                            params![job, body, digest.to_string()],
                        )?;
                        if !resumed {
                            settle(
                                &tx,
                                Settlement {
                                    job: scope.job,
                                    owner: request.owner,
                                    charge: 0,
                                    receipt: Digest::text(&format!("recorded/v1/{job}")),
                                    disposition: Disposition::Accepted(digest),
                                },
                            )?;
                        }
                        store::commit_authority(tx)?;
                        return Ok(saved.outcome);
                    }
                    outcome.grade = assess(&pack, &request.case, &values).ok();
                }
            }
        }
        let tx = self.immediate()?;
        self.checkpoint(request, scope, play, review, true)?;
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

        if !resumed {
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
        }
        store::commit_authority(tx)?;
        Ok(outcome)
    }
}

#[cfg(test)]
pub(crate) mod tests;
