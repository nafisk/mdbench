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
    pub scored: usize,
    pub reason: Option<String>,
    pub capacity: usize,
    pub peak: usize,
}

enum Step {
    Scored,
    Unscored,
    RetryAt(u64),
}

fn execute(db: &mut Store, item: &Work, active: &AtomicUsize, peak: &AtomicUsize) -> Result<Step> {
    let request = Request {
        key: activity()?,
        ..item.request.clone()
    };
    let reservation = match db.reserve(&request, None) {
        Ok(reservation) => reservation,
        Err(ledger::Error::Backoff(until)) => return Ok(Step::RetryAt(until as u64)),
        Err(e) => return Err(e.into()),
    };
    let used = active.fetch_add(1, Ordering::SeqCst) + 1;
    peak.fetch_max(used, Ordering::SeqCst);
    let result = db.recorded_trial(&request, reservation.id, item.trial);
    active.fetch_sub(1, Ordering::SeqCst);
    match result {
        Ok(outcome) if outcome.grade.is_some() => Ok(Step::Scored),
        Ok(_) => Ok(Step::Unscored),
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
    pub(super) fn schedule(&self, work: &[Work]) -> Result<Progress> {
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
        let limits = Limits {
            workers: capacity,
            execution: capacity,
            judging: 0,
            workspaces: capacity,
            providers: [(stage.recipient.clone(), capacity)].into(),
            aggregate: settings.aggregate.clone(),
            available_budget: settings.budget,
        };
        let mut schedule = Scheduler::default();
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
            let worker = Store::open(dir)?;
            worker.db.busy_timeout(Duration::from_secs(5))?;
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
            loop {
                let next = if stop {
                    if schedule.running() == 0 {
                        Next::Done
                    } else {
                        Next::Completion
                    }
                } else {
                    schedule.next(&limits, ledger::now()? as u64)
                };
                match next {
                    Next::Start(position) => {
                        let mut worker = stores.pop().ok_or(store::Error::Corrupt)?;
                        let item = &work[position];
                        let (active, peak, tx) = (&active, &peak, tx.clone());
                        let spawned = thread::Builder::new().spawn_scoped(scope, move || {
                            // Always signal the coordinator so a failed worker cannot strand the receiver.
                            let result =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    execute(&mut worker, item, active, peak)
                                }))
                                .unwrap_or_else(|_| {
                                    Err(Problem::failed("Worker stopped unexpectedly."))
                                });
                            let _ = tx.send((position, worker, result));
                        });
                        if spawned.is_err() {
                            schedule.finish(position);
                            progress.reason = Some("Worker creation failed.".into());
                            stop = true;
                        }
                    }
                    Next::Completion | Next::WakeAt(_) => {
                        let (index, worker, outcome) = if let Next::WakeAt(t) = next {
                            let timeout =
                                Duration::from_secs(t.saturating_sub(ledger::now()? as u64));
                            match rx.recv_timeout(timeout) {
                                Ok(message) => message,
                                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                                Err(_) => return Err(store::Error::Io.into()),
                            }
                        } else {
                            rx.recv().map_err(|_| store::Error::Io)?
                        };
                        let mut job = schedule.finish(index).ok_or(store::Error::Corrupt)?;
                        stores.push(worker);
                        match outcome {
                            Ok(Step::Scored) => progress.scored += 1,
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
