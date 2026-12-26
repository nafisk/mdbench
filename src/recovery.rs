//! Local recovery. The file lock proves liveness. A heartbeat is diagnostic only.
use super::*;
use crate::{
    evidence::{Kind, Scope},
    policy::settlement::{Disposition, Settlement, settle},
};
use rusqlite::Transaction;
use std::{
    fs::OpenOptions,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

fn blocked() -> Problem {
    Problem::invalid(
        "recovery",
        "Inspect the latest request and resolve outstanding deliveries before continuing.",
    )
}
fn parse<T: std::str::FromStr>(text: &str) -> Result<T> {
    text.parse().map_err(|_| store::Error::Corrupt.into())
}

#[derive(Serialize, serde::Deserialize, Debug)]
pub struct Pending {
    pub job: ActivityId,
    pub client_request: ActivityId,
    pub maximum: u64,
}

#[derive(Serialize, serde::Deserialize, Debug)]
pub struct Recovery {
    pub run: ActivityId,
    pub plan: Digest,
    pub previous: Digest,
    pub status: String,
    pub pending: Vec<Pending>,
    pub remaining: Vec<Remaining>,
}

#[derive(Serialize, serde::Deserialize, Debug)]
pub struct Remaining {
    pub trial: ActivityId,
    pub run: ActivityId,
    pub case: String,
    pub condition: usize,
    pub repetition: usize,
    pub grade_only: Option<ActivityId>,
}

impl Recovery {
    pub fn approval(&self) -> Result<Digest> {
        if self.remaining.is_empty()
            || !self.pending.is_empty()
            || !matches!(self.status.as_str(), "partial" | "failed" | "cancelled")
        {
            return Err(blocked());
        }
        Ok(Digest::document(
            store::encode(&("continue/v1", self))?.as_bytes(),
        ))
    }
}

pub(super) fn completion(tx: &Transaction<'_>, key: Digest) -> Result<&'static str> {
    let (planned, scored): (i64, i64) = tx.query_row(
        "SELECT count(*),count(*) FILTER (WHERE EXISTS(
            SELECT 1 FROM trial_outputs o JOIN trial_grades g ON g.job=o.job
            WHERE o.trial=b.trial AND json_type(g.result,'$.grade')='object'))
         FROM request_runs l JOIN trial_bindings b USING(run_id) WHERE l.request_id=?1",
        [key.to_string()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    match (planned, scored) {
        (0, _) => Err(store::Error::Corrupt.into()),
        (_, 0)
            if tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM request_runs r JOIN stage_attempts a USING(run_id)
          JOIN trial_findings f ON f.job=a.id WHERE r.request_id=?1)",
                [key.to_string()],
                |row| row.get::<_, bool>(0),
            )? =>
        {
            Ok("partial")
        }
        (_, 0) => Ok("failed"),
        (p, s) if p == s => Ok("complete"),
        _ => Ok("partial"),
    }
}

fn lock_file(db: &rusqlite::Connection, plan: Digest, create: bool) -> Result<(File, String)> {
    let dir = Path::new(db.path().ok_or(store::Error::UnsafeLocation)?)
        .parent()
        .ok_or(store::Error::UnsafeLocation)?;
    let path = dir.join(format!("owner-{plan}.lock"));
    let lock = OpenOptions::new()
        .create(create)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags((rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK).bits() as i32)
        .open(path)
        .map_err(|_| store::Error::UnsafeLocation)?;
    let meta = lock.metadata().map_err(|_| store::Error::Io)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        return Err(store::Error::UnsafeLocation.into());
    }
    Ok((lock, format!("{}-{}", meta.dev(), meta.ino())))
}

// Serialize equal regrades before taking the SQLite writer lock. The second
// caller can then inspect the accepted result under its own request key.
pub(super) fn grade_lock(db: &rusqlite::Connection, set: Digest) -> Result<File> {
    let (lock, _) = lock_file(db, set, true)?;
    lock.lock().map_err(|_| store::Error::Io)?;
    Ok(lock)
}

fn owner_lock(db: &rusqlite::Connection, plan: Digest, create: bool) -> Result<(File, String)> {
    let (lock, id) = lock_file(db, plan, create)?;
    lock.try_lock().map_err(|_| {
        Problem::invalid(
            "active",
            "The coordinator still owns this run. Inspect the active request.",
        )
    })?;
    Ok((lock, id))
}

pub(crate) fn migration_locks(tx: &Transaction<'_>) -> store::Result<Vec<File>> {
    let mut stmt = tx.prepare(
        "SELECT plan,lock_id FROM requests JOIN coordinators USING(owner) WHERE status='active'",
    )?;
    let mut rows = stmt.query([])?;
    let mut locks = vec![];
    while let Some(row) = rows.next()? {
        let plan = row
            .get::<_, String>(0)?
            .parse()
            .map_err(|_| store::Error::Corrupt)?;
        let (lock, id) = owner_lock(tx, plan, false).map_err(|_| store::Error::Busy)?;
        if id != row.get::<_, String>(1)? {
            return Err(store::Error::UnsafeLocation);
        }
        locks.push(lock);
    }
    Ok(locks)
}

impl Store {
    pub(crate) fn register_owner(
        &self,
        tx: &Transaction<'_>,
        plan: Digest,
        key: &str,
        owner: ActivityId,
    ) -> Result<File> {
        let (lock, id) = owner_lock(&self.db, plan, true)?;
        tx.execute(
            "INSERT INTO coordinators VALUES(?1,?2,?3,?4,?5)",
            params![
                owner.to_string(),
                key,
                self.partition()?.to_string(),
                id,
                ledger::now()?
            ],
        )?;
        Ok(lock)
    }

    pub(crate) fn abandoned_lock(
        &self,
        request: Digest,
        plan: Digest,
        inspect_only: bool,
    ) -> Result<File> {
        let (lock, id) = owner_lock(&self.db, plan, false)?;
        let matched:bool=self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM coordinators c JOIN requests r ON r.id=c.request_id
              WHERE c.owner=r.owner AND r.id=?1 AND (c.partition=?2 OR (?6 AND EXISTS(SELECT 1 FROM legacy_owners WHERE owner=c.owner))) AND c.lock_id=?3 AND r.principal=?4 AND r.plan=?5)",
            params![request.to_string(),self.partition()?.to_string(),id,principal(),plan.to_string(),inspect_only],|r|r.get(0))?;
        if !matched {
            return Err(blocked());
        }
        Ok(lock)
    }

    pub fn recovery(&self, run: ActivityId) -> Result<Recovery> {
        let tx = self.db.unchecked_transaction()?;
        let view = self.remaining(run)?;
        tx.commit()?;
        Ok(view)
    }

    fn remaining(&self, run: ActivityId) -> Result<Recovery> {
        let (plan,previous,status):(String,String,String)=self.db.query_row(
            "SELECT plan,id,status FROM current_runs l JOIN request_state r ON r.id=l.request_id WHERE run_id=?1 AND principal=?2",
            params![run.to_string(),principal()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let mut active=self.db.prepare("SELECT a.id,a.request_key,a.maximum FROM stage_attempts a
            JOIN current_runs l USING(run_id) WHERE l.request_id=?1 AND a.state IN ('sent','unresolved') ORDER BY a.id")?;
        let mut rows = active.query([&previous])?;
        let mut pending = vec![];
        while let Some(row) = rows.next()? {
            pending.push(Pending {
                job: parse(&row.get::<_, String>(0)?)?,
                client_request: parse(&row.get::<_, String>(1)?)?,
                maximum: u64::try_from(row.get::<_, i64>(2)?).map_err(|_| store::Error::Corrupt)?,
            });
        }
        let limits = self.review(parse(&plan)?)?.settings;
        let mut slots=self.db.prepare("SELECT b.trial,b.run_id,b.case_id,l.position,b.repetition,a.id,a.state,o.answer
            FROM trial_bindings b JOIN current_runs l USING(run_id) JOIN launch_slots s ON b.trial=s.trial
            LEFT JOIN stage_attempts a ON a.run_id=b.run_id AND a.case_id=b.case_id AND a.repetition=b.repetition
               AND a.stage='execution' AND a.state NOT IN ('released','retryable')
            LEFT JOIN trial_outputs o ON o.job=a.id AND o.trial=b.trial
            LEFT JOIN trial_grades g ON g.job=a.id
            WHERE l.request_id=?1 AND g.job IS NULL
            AND (SELECT count(*) FROM stage_attempts x
               WHERE x.run_id=b.run_id AND x.case_id=b.case_id AND x.repetition=b.repetition
               AND x.stage=CASE WHEN a.id IS NULL THEN 'execution' ELSE 'judging' END AND x.state='retryable')
                <= CASE WHEN a.id IS NULL THEN ?2 ELSE ?3 END
            AND NOT EXISTS(
                SELECT 1 FROM judge_inputs i JOIN stage_attempts j ON j.id=i.job
                WHERE i.source_job=a.id AND j.state IN ('failed','completed'))
            ORDER BY s.position")?;
        let mut rows = slots.query(params![
            previous,
            limits.execution.retries,
            limits.judge.as_ref().map_or(0, |j| j.retries)
        ])?;
        let mut remaining = vec![];
        while let Some(row) = rows.next()? {
            let trial = parse(&row.get::<_, String>(0)?)?;
            let grade_only = match row.get::<_, Option<String>>(5)? {
                None => None,
                Some(id) => {
                    let Some(answer) = row.get::<_, Option<String>>(7)? else {
                        continue;
                    };
                    if !matches!(row.get::<_, String>(6)?.as_str(), "failed" | "completed") {
                        continue;
                    }
                    let job = parse(&id)?;
                    if self
                        .required(Scope { job, trial }, parse(&answer)?, Kind::Patch)
                        .is_err()
                    {
                        continue;
                    }
                    Some(job)
                }
            };
            remaining.push(Remaining {
                trial,
                run: parse(&row.get::<_, String>(1)?)?,
                case: row.get(2)?,
                condition: usize::try_from(row.get::<_, i64>(3)?)
                    .map_err(|_| store::Error::Corrupt)?,
                repetition: usize::try_from(row.get::<_, i64>(4)?)
                    .map_err(|_| store::Error::Corrupt)?,
                grade_only,
            });
        }
        Ok(Recovery {
            run,
            plan: parse(&plan)?,
            previous: parse(&previous)?,
            status,
            pending,
            remaining,
        })
    }

    /// Never dispatch from reconciliation. A matching saved simulation answer
    /// proves completion at zero cost. All other unknown receipts stay reserved.
    pub fn reconcile(&self, run: ActivityId) -> Result<Recovery> {
        let tx = self.immediate()?;
        let view = self.remaining(run)?;
        let _lock = self.abandoned_lock(view.previous, view.plan, true)?;
        let updated = self.check_delivery(&tx, view)?;
        store::commit_authority(tx)?;
        Ok(updated)
    }

    fn check_delivery(&self, tx: &Transaction<'_>, view: Recovery) -> Result<Recovery> {
        let owner: String = tx.query_row(
            "SELECT owner FROM requests WHERE id=?1",
            [view.previous.to_string()],
            |r| r.get(0),
        )?;
        let foreign:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM stage_attempts a LEFT JOIN runtime_handles h ON h.job=a.id
            WHERE a.owner=?1 AND a.state IN ('reserved','sent','unresolved') AND (h.owner IS NOT a.owner OR h.client_request IS NOT a.request_key
            OR h.label IS NOT 'mdbench-'||a.owner||'-'||a.id OR NOT EXISTS(SELECT 1 FROM current_runs l WHERE l.run_id=a.run_id AND l.request_id=?2)))",
            params![owner,view.previous.to_string()],|r|r.get(0))?;
        if foreign {
            return Err(blocked());
        }
        interrupt_owner(tx, &owner, "Coordinator interrupted.", false)?;
        stop::release_unfinished(tx, &owner)?;
        for item in &view.pending {
            if item.maximum != 0 {
                continue;
            }
            let job = item.job.to_string();
            let saved:Option<(String,String)>=tx.query_row("SELECT o.trial,o.answer FROM trial_outputs o JOIN stage_attempts a ON o.job=a.id
                JOIN trial_bindings b ON b.trial=o.trial AND b.run_id=a.run_id AND b.case_id=a.case_id AND b.repetition=a.repetition
                WHERE a.id=?1 AND a.owner=?2 AND o.simulated=1 AND a.state='unresolved' AND a.stage='execution'",
                params![job,owner],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
            if let Some((trial, answer)) = saved {
                let scope = Scope {
                    job: item.job,
                    trial: parse(&trial)?,
                };
                if self.required(scope, parse(&answer)?, Kind::Patch).is_ok() {
                    settle(
                        tx,
                        Settlement {
                            job: item.job,
                            owner: parse(&owner)?,
                            charge: 0,
                            receipt: Digest::text(&format!("recorded/v1/{job}")),
                            disposition: Disposition::Cancelled,
                        },
                    )?;
                }
            }
        }
        if view.status == "active" {
            let status = completion(tx, view.previous)?;
            tx.execute("UPDATE requests SET status=?2,reason=CASE WHEN ?2='complete' THEN NULL ELSE reason END WHERE id=?1",
               params![view.previous.to_string(),status])?;
        }
        self.remaining(view.run)
    }

    pub fn continue_run(
        &mut self,
        run: ActivityId,
        launch: &Launch<'_>,
        interrupt: &AtomicBool,
    ) -> Result<Receipt> {
        let control = Control {
            interrupt,
            started: Instant::now(),
        };
        self.db.busy_timeout(std::time::Duration::from_secs(5))?;
        let key = request_id(launch.key)?;
        let payload =
            Digest::document(store::encode(&("continue/v1", run, launch))?.as_bytes()).to_string();
        let tx = self.admission()?;
        if let Some(prior) = tx
            .query_row(
                "SELECT payload FROM requests WHERE id=?1 AND principal=?2",
                params![key.to_string(), principal()],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            if prior != payload {
                return Err(blocked());
            }
            return self.receipt(key);
        }
        let view = self.remaining(run)?;
        if view.approval()? != launch.approval || view.plan != launch.plan {
            return Err(blocked());
        }
        let _lock = self.abandoned_lock(view.previous, view.plan, false)?;
        let owner = activity()?;
        let at = ledger::now()?;
        let id = key.to_string();
        let previous = view.previous.to_string();
        let root: String = tx.query_row(
            "SELECT coalesce((SELECT root FROM continuations WHERE request_id=?1),?1)",
            [&previous],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO requests VALUES(?1,?2,?3,?4,?5,?6,?7,'active',NULL)",
            params![
                id,
                principal(),
                payload,
                view.plan.to_string(),
                launch.grant.to_string(),
                owner.to_string(),
                at
            ],
        )?;
        tx.execute(
            "INSERT INTO continuations VALUES(?1,?2,?3)",
            params![id, root, previous],
        )?;
        tx.execute("INSERT INTO coordinators SELECT ?1,?2,partition,lock_id,?3 FROM coordinators WHERE request_id=?4",
            params![owner.to_string(),id,at,previous])?;
        let mut work = Vec::new();
        for slot in view.remaining {
            let request = Request {
                plan: view.plan,
                approval: view.plan,
                grant: launch.grant,
                owner,
                run: slot.run,
                case: slot.case,
                condition: slot.condition,
                repetition: slot.repetition,
                phase: Phase::Execution,
                key: activity()?,
            };
            if work.is_empty() && !runtime::supports(&self.authorize_stage(&request, None, at)?) {
                return Err(blocked());
            }
            work.push(Work {
                request,
                trial: slot.trial,
                saved: slot.grade_only,
            });
        }
        store::commit_authority(tx)?;
        self.finish_work(key, &work, control)
    }
}

#[path = "recovery/operations.rs"]
mod operations;

#[cfg(test)]
#[path = "recovery/tests.rs"]
pub(crate) mod tests;
