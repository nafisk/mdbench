use super::*;
use crate::scheduler::{Job, Limits, Next, Scheduler};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

#[derive(Default)]
pub(super) struct Progress {
    pub reason: Option<String>,
    pub capacity: usize,
    pub peak: usize,
}

enum Step {
    Scored,
    Unscored,
    RetryAt(u64),
    Grade(ActivityId),
    JudgeLimit,
}

fn execute(
    db: &mut Store,
    item: &Work,
    grading: Option<ActivityId>,
    control: Control<'_>,
    active: &AtomicUsize,
    peak: &AtomicUsize,
    handoff: Option<mpsc::Sender<()>>,
) -> Result<Step> {
    let request = Request {
        key: activity()?,
        ..item.request.clone()
    };
    let grade = |db: &Store, job| {
        db.deferred_findings(job, item.trial)
            .map_err(|_| Problem::failed("Cannot verify grading evidence."))
    };
    if let Some(job) = grading {
        let findings = grade(db, job)?.ok_or(store::Error::Missing)?;
        let used = active.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(used, Ordering::SeqCst);
        let result = db.judge_saved(&request, findings, control);
        active.fetch_sub(1, Ordering::SeqCst);
        return match result {
            Ok(outcome) if outcome.grade.is_some() => Ok(Step::Scored),
            Err(runtime::Error::Admission(ledger::Error::JudgeLimit)) => Ok(Step::JudgeLimit),
            Err(runtime::Error::Admission(ledger::Error::Backoff(until))) => {
                Ok(Step::RetryAt(until as u64))
            }
            Err(runtime::Error::Stopped(reason)) => Err(Problem::failed(reason)),
            _ => Ok(Step::Unscored),
        };
    }
    if let Some(job) = item.saved {
        if grade(db, job)?.is_some() {
            return Ok(Step::Grade(job));
        }
        let used = active.fetch_add(1, Ordering::SeqCst) + 1;
        peak.fetch_max(used, Ordering::SeqCst);
        let result = db.resume_grade(&request, job, item.trial, control);
        active.fetch_sub(1, Ordering::SeqCst);
        let result = result.map_err(|_| Problem::failed("Could not grade the saved answer."))?;
        return Ok(if result.grade.is_some() {
            Step::Scored
        } else if grade(db, job)?.is_some() {
            Step::Grade(job)
        } else {
            Step::Unscored
        });
    }
    let reservation = match db.reserve(&request, None) {
        Ok(reservation) => reservation,
        Err(ledger::Error::Exhausted) => return Ok(Step::Unscored),
        Err(ledger::Error::Backoff(until)) => return Ok(Step::RetryAt(until as u64)),
        Err(e) => return Err(e.into()),
    };
    let used = active.fetch_add(1, Ordering::SeqCst) + 1;
    peak.fetch_max(used, Ordering::SeqCst);
    let result = db.play_until(&request, reservation.id, item.trial, control, handoff);
    active.fetch_sub(1, Ordering::SeqCst);
    match result {
        Ok(outcome) if outcome.grade.is_some() => Ok(Step::Scored),
        Ok(_) if grade(db, reservation.id)?.is_some() => Ok(Step::Grade(reservation.id)),
        Ok(_) => Ok(Step::Unscored),
        Err(runtime::Error::Stopped(reason)) => Err(Problem::failed(reason)),
        Err(_) => {
            let deadline: Option<i64> = db
                .db
                .query_row(
                    "SELECT retry_at FROM attempt_receipts r JOIN stage_attempts a ON r.job=a.id
                 WHERE a.id=?1 AND a.state='retryable'",
                    [reservation.id.to_string()],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(until) = deadline {
                return Ok(Step::RetryAt(until as u64));
            }
            // Only sent work can become uncertain. Never release a possibly delivered request.
            if db.db.query_row(
                "SELECT state='sent' FROM stage_attempts WHERE id=?1",
                [reservation.id.to_string()],
                |r| r.get::<_, bool>(0),
            )? {
                db.uncertain(reservation.id, request.owner)?;
            }
            Err(Problem::failed("A trial stopped before grading completed."))
        }
    }
}

impl Store {
    pub(super) fn schedule(&self, work: &[Work], control: Control<'_>) -> Result<Progress> {
        let review = self.review(work.first().ok_or(store::Error::Corrupt)?.request.plan)?;
        let setup = self.draft(review.draft, Some(review.candidate.draft_revision()))?;
        let settings = &review.settings;
        let stage = &settings.execution;
        let capacity = setup
            .setup()
            .workers
            .map_or(usize::MAX, usize::from)
            .min(work.len())
            .min(settings.aggregate.processes as usize)
            .min(thread::available_parallelism().map_or(1, usize::from));
        let mut limits = Limits {
            workers: capacity,
            execution: capacity,
            judging: if settings.judge.is_some() {
                capacity
            } else {
                0
            },
            workspaces: capacity,
            providers: std::iter::once(stage)
                .chain(settings.judge.iter())
                .map(|s| (s.recipient.clone(), capacity))
                .collect(),
            aggregate: settings.aggregate.clone(),
            available_budget: settings.budget,
        };
        let paired = review.candidate.conditions().len() > 1;
        let mut schedule = Scheduler::for_plan(paired);
        let mut grading = vec![None; work.len()];
        for (position, item) in work.iter().enumerate() {
            schedule.enqueue(Job {
                position,
                case: item.request.case.clone(),
                condition: item.request.condition,
                phase: item.request.phase,
                provider: stage.recipient.clone(),
                resources: stage.resources.clone(),
                maximum: stage.max_cost.ok_or(ledger::Error::UnknownTariff)?,
                ready_at: 0,
            });
        }
        let dir = Path::new(self.db.path().ok_or(store::Error::UnsafeLocation)?)
            .parent()
            .ok_or(store::Error::UnsafeLocation)?;
        let mut stores = vec![];
        let mut remaining = limits.aggregate.clone();
        while stores.len() < capacity && remaining.consume(&stage.resources).is_ok() {
            let mut worker = Store::open(dir)?;
            worker.writer = self.writer.clone();
            stores.push(worker);
        }
        let mut progress = Progress {
            capacity: stores.len(),
            ..Progress::default()
        };
        let active = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let (tx, rx) = mpsc::channel();
        thread::scope(|scope| -> Result<()> {
            let mut stop = false;
            let mut beat = Instant::now();
            loop {
                let first = &work[0].request;
                if !stop && beat.elapsed() >= Duration::from_secs(1) {
                    let heartbeat = self.immediate()?;
                    heartbeat.execute(
                        "UPDATE coordinators SET heartbeat=?1 WHERE owner=?2",
                        params![ledger::now()?, first.owner.to_string()],
                    )?;
                    heartbeat.commit()?;
                    beat = Instant::now();
                }
                if !stop && (control.cancelled() || control.expired(settings.aggregate.seconds)) {
                    let tx = self.immediate()?;
                    let reason = if control.cancelled() {
                        "Stopped by user."
                    } else {
                        "Aggregate time limit exceeded."
                    };
                    interrupt_owner(&tx, &first.owner.to_string(), reason, control.cancelled())?;
                    store::commit_authority(tx)?;
                    stop = true;
                }
                if !stop && self.check_owner(first).is_err() {
                    stop = true;
                }
                let next = if stop {
                    if schedule.running() == 0 {
                        Next::Done
                    } else {
                        Next::Completion
                    }
                } else {
                    if settings.budget > 0 {
                        // Scheduler already reserves active jobs. The ledger checks
                        // all grant usage again under the writer lock at admission.
                        let spent = self.charges(first.plan)?;
                        limits.available_budget = settings
                            .budget
                            .saturating_sub(spent.confirmed)
                            .saturating_sub(spent.unresolved);
                    }
                    schedule.next(&limits, ledger::now()? as u64)
                };
                match next {
                    Next::Start(position) => {
                        let mut worker = stores.pop().ok_or(store::Error::Corrupt)?;
                        let item = &work[position];
                        let grade = grading[position];
                        let (active, peak, tx) = (&active, &peak, tx.clone());
                        let (handoff, started) =
                            if paired && grade.is_none() && item.saved.is_none() {
                                let (tx, rx) = mpsc::channel();
                                (Some(tx), Some(rx))
                            } else {
                                (None, None)
                            };
                        let spawned = thread::Builder::new().spawn_scoped(scope, move || {
                            // Always signal the coordinator so a failed worker cannot strand the receiver.
                            let result =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    execute(
                                        &mut worker,
                                        item,
                                        grade,
                                        control,
                                        active,
                                        peak,
                                        handoff,
                                    )
                                }))
                                .unwrap_or_else(|_| {
                                    Err(Problem::failed("Worker stopped unexpectedly."))
                                });
                            let _ = tx.send((position, worker, result));
                        });
                        // Order handoffs only. Work after dispatch remains concurrent.
                        // Dropping a sender on any early return also releases this gate.
                        if let Some(started) = started {
                            while !control.cancelled()
                                && !control.expired(settings.aggregate.seconds)
                                && matches!(
                                    started.recv_timeout(Duration::from_millis(50)),
                                    Err(mpsc::RecvTimeoutError::Timeout)
                                )
                            {}
                        }
                        if spawned.is_err() {
                            schedule.finish(position);
                            progress.reason = Some("Worker creation failed.".into());
                            stop = true;
                        }
                    }
                    Next::Completion | Next::WakeAt(_) => {
                        // Interrupt has its own path, even during provider backoff.
                        let (index, worker, outcome) =
                            match rx.recv_timeout(Duration::from_millis(50)) {
                                Ok(message) => message,
                                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                                Err(_) => return Err(store::Error::Io.into()),
                            };
                        let mut job = schedule.finish(index).ok_or(store::Error::Corrupt)?;
                        stores.push(worker);
                        match outcome {
                            Ok(Step::Scored) => {}
                            Ok(Step::JudgeLimit) => {
                                progress.reason = Some(
                                    "Judge allowance exhausted. Continue with a renewed grant."
                                        .into(),
                                )
                            }
                            Ok(Step::Grade(source)) => {
                                let judge = settings.judge.as_ref().ok_or(store::Error::Corrupt)?;
                                job.phase = Phase::Judging;
                                job.provider = judge.recipient.clone();
                                job.resources = judge.resources.clone();
                                job.maximum = judge.max_cost.ok_or(ledger::Error::UnknownTariff)?;
                                grading[index] = Some(source);
                                schedule.enqueue(job);
                            }
                            Ok(Step::RetryAt(t)) => {
                                job.ready_at = t;
                                schedule.enqueue(job);
                            }
                            Ok(Step::Unscored) => {
                                progress.reason =
                                    Some("Some required evidence was unavailable.".into())
                            }
                            Err(e) => {
                                progress.reason = Some(e.message);
                                stop = true;
                            }
                        }
                    }
                    Next::Done => break,
                    Next::Blocked(which) => {
                        progress.reason = Some(format!("Insufficient {which} capacity."));
                        break;
                    }
                }
            }
            Ok(())
        })?;
        progress.peak = peak.load(Ordering::SeqCst);
        Ok(progress)
    }
}
