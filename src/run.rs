//! One deliberate approval freezes every condition and trial before the first reservation.
#[path = "grade_set.rs"]
pub mod grade_set;
mod inspect;
mod replay;
pub use replay::{Replay, declared_name};
#[path = "recovery.rs"]
pub mod recovery;
mod stop;
mod workers;
use crate::{
    identity::{ActivityId, Digest},
    input,
    plan::Condition,
    policy::ledger::{self, Phase, Request},
    report::{Problem, Result, Status},
    runtime,
    store::{self, Record, Run, Store},
};
pub use inspect::{AttemptView, JudgeAttempt, Provenance, RunView, TestView, TrialView};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::fs::File;
use std::{sync::atomic::AtomicBool, time::Instant};
pub(crate) use stop::{Control, interrupt_owner};

impl From<rusqlite::Error> for Problem {
    fn from(e: rusqlite::Error) -> Self {
        store::Error::from(e).into()
    }
}
impl From<ledger::Error> for Problem {
    fn from(e: ledger::Error) -> Self {
        match e {
            ledger::Error::Store(e) => e.into(),
            ledger::Error::Review(e) => e.into(),
            ledger::Error::Bound(limit) => Problem::invalid(
                "limit",
                format!("Increase available {limit} or lower concurrency."),
            ),
            ledger::Error::UnknownTariff => {
                Problem::invalid("cost", "Choose a stage with a known maximum charge.")
            }
            ledger::Error::Claimed => {
                Problem::invalid("claimed", "Inspect the existing attempt before continuing.")
            }
            _ => Problem::invalid(
                "authority",
                "Check the approved plan, grant, expiry and stage limits.",
            ),
        }
    }
}
fn activity() -> Result<ActivityId> {
    ActivityId::new().map_err(|_| Problem::failed("Could not allocate an ID."))
}
pub(crate) fn principal() -> i64 {
    i64::from(rustix::process::geteuid().as_raw())
}
pub(crate) fn request_id(key: &str) -> Result<Digest> {
    if key.is_empty()
        || key.len() > 128
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    {
        return Err(Problem::invalid(
            "request",
            "Supply a short, unique alphanumeric request ID.",
        ));
    }
    input::check_text(key)?;
    Ok(Digest::list(&[
        Digest::text("request/v1"),
        Digest::integer(principal().into()),
        Digest::text(key),
    ]))
}

#[derive(Serialize)]
pub struct Launch<'a> {
    pub plan: Digest,
    pub approval: Digest,
    pub grant: ActivityId,
    pub key: &'a str,
}

#[derive(Serialize)]
pub struct Receipt {
    pub request: Digest,
    pub plan: Digest,
    pub runs: Vec<ActivityId>,
    pub status: String,
    pub reason: Option<String>,
    pub capacity: Option<i64>,
    pub peak: Option<i64>,
}
impl Receipt {
    pub fn exit(&self) -> Status {
        match self.status.as_str() {
            "complete" => Status::Complete,
            "active" | "partial" => Status::Partial,
            "invalid" => Status::Invalid,
            "cancelled" => Status::Cancelled,
            _ => Status::Failed,
        }
    }
}

struct Work {
    saved: Option<ActivityId>,
    request: Request,
    trial: ActivityId,
}

impl Store {
    pub fn lookup(&self, key: &str) -> Result<Receipt> {
        self.receipt(request_id(key)?)
    }

    pub(crate) fn receipt(&self, key: Digest) -> Result<Receipt> {
        let (plan, status, reason): (String, String, Option<String>) = self.db.query_row(
            "SELECT plan,status,reason FROM requests WHERE id=?1 AND principal=?2",
            params![key.to_string(), principal()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if let Some(s) = &reason {
            input::check_text(s)?;
        }
        let mut stmt = self
            .db
            .prepare("SELECT run_id FROM request_runs WHERE request_id=?1 ORDER BY position")?;
        let mut runs = stmt
            .query_map([key.to_string()], |r| r.get::<_, String>(0))?
            .map(|r| r?.parse().map_err(|_| store::Error::Corrupt))
            .collect::<store::Result<Vec<_>>>()?;
        let plan = plan.parse().map_err(|_| store::Error::Corrupt)?;
        if runs.is_empty()
            && self.author_plan(plan)?.is_none()
            && let Some(spec) = self.review(plan)?.regrade
        {
            runs.push(spec.run)
        }
        let occupancy: Option<(i64, i64)> = self
            .db
            .query_row(
                "SELECT capacity,peak FROM occupancy WHERE request_id=?1",
                [key.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(Receipt {
            capacity: occupancy.map(|v| v.0),
            peak: occupancy.map(|v| v.1),
            request: key,
            plan,
            runs,
            status,
            reason,
        })
    }

    fn freeze(&self, launch: &Launch<'_>, key: Digest) -> Result<Option<(File, Vec<Work>)>> {
        let payload = Digest::document(store::encode(&("run/v1", launch))?.as_bytes()).to_string();
        let key = key.to_string();
        let tx = self.admission()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT payload FROM requests WHERE id=?1 AND principal=?2",
                params![key, principal()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(prior) = existing {
            if prior != payload {
                return Err(Problem::invalid(
                    "conflict",
                    "Request ID already used with different inputs.",
                ));
            }
            return Ok(None);
        }
        let plan = launch.plan.to_string();
        let active: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM requests WHERE plan=?1 AND status='active')",
            [&plan],
            |r| r.get(0),
        )?;
        if active {
            return Err(Problem::invalid(
                "active",
                "Look up the active request for this plan.",
            ));
        }
        let review = self.review(launch.plan)?;
        let candidate = &review.candidate;
        if review.pilot.is_some()
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM requests WHERE grant_id=?1)",
                [launch.grant.to_string()],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(Problem::invalid(
                "pilot_grant",
                "A new pilot requires a fresh pilot grant.",
            ));
        }
        if review.regrade.is_some() || !runtime::supports(&review) {
            return Err(Problem::invalid(
                "profile",
                "Use the pinned offline simulation profile.",
            ));
        }
        let mut available = review.settings.aggregate.clone();
        available.consume(&review.settings.execution.resources)?;
        // Each slot requires at least an ID, a run reference and a request reference.
        if candidate.slots() as u128 * 128 > u128::from(available.storage_bytes) {
            return Err(Problem::invalid(
                "storage",
                "Reduce trials or increase the aggregate storage limit.",
            ));
        }
        let started = ledger::now()?;
        let owner = activity()?;
        let first = activity()?;
        let template = Request {
            plan: launch.plan,
            approval: launch.approval,
            grant: launch.grant,
            owner,
            run: first,
            condition: 0,
            case: candidate
                .members()
                .first()
                .ok_or(store::Error::Corrupt)?
                .id
                .clone(),
            repetition: 1,
            phase: Phase::Execution,
            key: activity()?,
        };
        self.authorize_stage(&template, None, started)?;
        tx.execute(
            "INSERT INTO requests VALUES(?1,?2,?3,?4,?5,?6,?7,'active',NULL)",
            params![
                key,
                principal(),
                payload,
                plan,
                launch.grant.to_string(),
                owner.to_string(),
                started
            ],
        )?;
        let lock = self.register_owner(&tx, launch.plan, &key, owner)?;
        let mut runs = vec![];
        for (i, condition) in candidate.conditions().iter().enumerate() {
            let id = if i == 0 { first } else { activity()? };
            let parent = match review.parent {
                Some(id) => Some(id),
                None => tx
                    .query_row(
                        "SELECT h.run_id FROM history h JOIN launch_runs l USING(run_id)
                JOIN requests r ON r.id=l.request_id WHERE r.plan=?1 AND l.position=?2
                AND r.status!='active' AND r.principal=?3 ORDER BY h.number DESC LIMIT 1",
                        params![plan, i as i64, principal()],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()?
                    .map(|s| s.parse().map_err(|_| store::Error::Corrupt))
                    .transpose()?,
            };
            let run = Run {
                id,
                parent,
                started,
                title: candidate.source().name.clone(),
                version: candidate.source().release.clone(),
                suite: candidate.suite(),
                skill: match condition {
                    Condition::Skill(id) => Some(*id),
                    Condition::WithoutSkill => None,
                },
                settings: Digest::document(store::encode(&review.settings)?.as_bytes()),
                trials: candidate.members().len() * candidate.repetitions(),
                simulated: true,
            };
            let supplied = run.skill.is_some();
            Self::insert_record(&tx, &Record::new(run, vec![]))?;
            tx.execute(
                "INSERT INTO run_provenance VALUES(?1,1,?2,?3,?4)",
                params![
                    id.to_string(),
                    env!("CARGO_PKG_VERSION"),
                    supplied,
                    if supplied {
                        "unknown"
                    } else {
                        "not_applicable"
                    }
                ],
            )?;
            tx.execute(
                "INSERT INTO run_bindings VALUES(?1,?2,?3)",
                params![id.to_string(), plan, i as i64],
            )?;
            tx.execute(
                "INSERT INTO launch_runs VALUES(?1,?2,?3)",
                params![id.to_string(), key, i as i64],
            )?;
            runs.push(id);
        }
        let seed = Digest::text(&activity()?.to_string());
        if runs.len() > 1 {
            tx.execute(
                "INSERT INTO comparison_groups VALUES(?1,?2,?3)",
                params![
                    key,
                    seed.to_string(),
                    review
                        .pilot
                        .as_ref()
                        .map_or("balanced-rotation/v1", |p| p.order.as_str())
                ],
            )?;
        }
        let order = crate::scheduler::permutation(seed, runs.len());
        let mut work = vec![];
        let count = candidate.members().len();
        let pairs = count * candidate.repetitions();
        let shuffled = review.pilot.as_ref().map(|_| {
            crate::scheduler::permutation(Digest::list(&[seed, Digest::text("pairs")]), pairs)
        });
        for position in 0..pairs {
            let index = shuffled.as_ref().map_or(position, |order| order[position]);
            let repetition = index / count + 1;
            let member = &candidate.members()[index % count];
            // Alternate the leading condition without changing the review order.
            for offset in 0..runs.len() {
                let stride = (candidate.members().len() % runs.len()).max(1);
                let lead = if shuffled.is_some() {
                    position
                } else {
                    index % count + (repetition - 1) * stride
                };
                let condition = order[(lead + offset) % runs.len()];
                let run = runs[condition];
                let trial = activity()?;
                let request = Request {
                    run,
                    condition,
                    case: member.id.clone(),
                    repetition,
                    key: activity()?,
                    ..template.clone()
                };
                tx.execute(
                    "INSERT INTO trial_bindings VALUES(?1,?2,?3,?4)",
                    params![
                        trial.to_string(),
                        run.to_string(),
                        member.id,
                        repetition as i64
                    ],
                )?;
                tx.execute(
                    "INSERT INTO launch_slots VALUES(?1,?2,?3)",
                    params![trial.to_string(), key, work.len() as i64],
                )?;
                work.push(Work {
                    request,
                    trial,
                    saved: None,
                });
            }
        }
        store::commit_authority(tx)?;
        Ok(Some((lock, work)))
    }

    pub fn launch(&mut self, launch: &Launch<'_>) -> Result<Receipt> {
        self.launch_until(launch, &AtomicBool::new(false))
    }

    pub fn launch_until(&mut self, launch: &Launch<'_>, interrupt: &AtomicBool) -> Result<Receipt> {
        let control = Control {
            interrupt,
            started: Instant::now(),
        };
        self.db.busy_timeout(std::time::Duration::from_secs(5))?;
        let key = request_id(launch.key)?;
        if let Some(spec) = self.review(launch.plan)?.regrade {
            return self.regrade(launch, key, control, &spec);
        }
        let Some((_lock, work)) = self.freeze(launch, key)? else {
            return self.receipt(key);
        };
        self.finish_work(key, &work, control)
    }

    fn finish_work(&mut self, key: Digest, work: &[Work], control: Control<'_>) -> Result<Receipt> {
        let progress = self
            .schedule(work, control)
            .unwrap_or_else(|e| workers::Progress {
                reason: Some(e.message),
                ..Default::default()
            });
        let reason = progress.reason;
        let tx = self.write()?;
        // A continuation can cover fewer slots than the original evaluation.
        let status = recovery::completion(&tx, key)?;
        if control.cancelled() {
            interrupt_owner(
                &tx,
                &work[0].request.owner.to_string(),
                "Stopped by user.",
                true,
            )?;
        }
        // All owned threads have joined. A panicked worker may have left a claim.
        stop::release_unfinished(&tx, &work[0].request.owner.to_string())?;
        if progress.capacity > 0 {
            tx.execute(
                "INSERT INTO occupancy VALUES(?1,?2,?3)",
                params![
                    key.to_string(),
                    progress.capacity as i64,
                    progress.peak as i64
                ],
            )?;
        }
        tx.execute(
            "UPDATE requests SET status=?1,reason=?2 WHERE id=?3 AND status='active'",
            params![status, reason, key.to_string()],
        )?;
        store::commit_authority(tx)?;
        self.receipt(key)
    }
}

#[cfg(test)]
mod pilot_tests;
