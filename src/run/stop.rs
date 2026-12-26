//! Stop and dispatch use the same SQLite writer lock. Signals only set a flag.
use super::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

#[derive(Clone, Copy)]
pub(crate) struct Control<'a> {
    pub interrupt: &'a AtomicBool,
    pub started: Instant,
}

impl Control<'_> {
    pub fn cancelled(self) -> bool {
        self.interrupt.load(Ordering::Acquire)
    }
    pub fn expired(self, seconds: u64) -> bool {
        self.started.elapsed().as_secs() >= seconds
    }
}

pub(crate) fn interrupt_owner(
    tx: &rusqlite::Transaction<'_>,
    owner: &str,
    reason: &str,
    cancelled: bool,
) -> store::Result<()> {
    let changed = tx.execute(
        "UPDATE requests SET reason=?2,status=CASE WHEN ?3 THEN 'cancelled'
          WHEN EXISTS(SELECT 1 FROM stage_attempts a JOIN trial_grades g ON g.job=a.id
            WHERE a.owner=?1) THEN 'partial' ELSE 'failed' END
         WHERE owner=?1 AND status='active'",
        params![owner, reason, cancelled],
    )?;
    if changed > 0 {
        release_unfinished(tx, owner)?;
    }
    Ok(())
}

pub(super) fn release_unfinished(tx: &rusqlite::Transaction<'_>, owner: &str) -> store::Result<()> {
    tx.execute(
        "UPDATE stage_attempts SET state='released',charged=0
            WHERE owner=?1 AND state='reserved'",
        [owner],
    )?;
    tx.execute(
        "UPDATE stage_attempts SET state='unresolved'
            WHERE owner=?1 AND state='sent'",
        [owner],
    )?;
    Ok(())
}

impl Store {
    pub fn stop(&self, key: &str) -> Result<Receipt> {
        let id = request_id(key)?;
        let tx = self.immediate()?;
        let owner: String = tx.query_row(
            "SELECT owner FROM requests WHERE id=?1 AND principal=?2",
            params![id.to_string(), principal()],
            |r| r.get(0),
        )?;
        interrupt_owner(&tx, &owner, "Stopped by user.", true)?;
        store::commit_authority(tx)?;
        self.receipt(id)
    }

    pub(crate) fn check_owner(&self, request: &Request) -> std::result::Result<(), ledger::Error> {
        let blocked: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM current_runs l JOIN requests r ON r.id=l.request_id
                WHERE l.run_id=?1 AND (r.status!='active' OR r.owner!=?2 OR r.grant_id!=?3
                OR r.principal!=?4 OR r.plan!=?5))",
            params![
                request.run.to_string(),
                request.owner.to_string(),
                request.grant.to_string(),
                principal(),
                request.plan.to_string()
            ],
            |r| r.get(0),
        )?;
        if blocked {
            return Err(ledger::Error::InvalidSlot);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        pack::registry::Action,
        policy::settlement::{Disposition, Settlement, settle},
        runtime::tests::Fixture,
    };

    #[test]
    fn stop_revoke_and_quarantine_prevent_another_grant_taking_over() {
        for action in ["stop", "revoke", "quarantine"] {
            let mut f = Fixture::new();
            let launch = Launch {
                key: "stop-case",
                plan: f.request.plan,
                approval: f.request.plan,
                grant: f.request.grant,
            };
            let (_lock, work) =
                f.db.freeze(&launch, request_id(launch.key).unwrap())
                    .unwrap()
                    .unwrap();
            let mut request = work[0].request.clone();
            let job = f.db.reserve(&request, None).unwrap().id;
            let other = f.db.reserve(&work[1].request, None).unwrap().id;
            let replacement = activity().unwrap();
            f.db.db.execute("INSERT INTO stage_grants SELECT ?1, plan,principal,expires,ceiling,execution,judging,0,partition FROM stage_grants",[replacement.to_string()]).unwrap();
            f.db.db
                .execute(
                    "UPDATE stage_attempts SET state='sent',maximum=7 WHERE id=?1",
                    [job.to_string()],
                )
                .unwrap();
            let alternate = Request {
                grant: replacement,
                owner: activity().unwrap(),
                ..work[2].request.clone()
            };
            assert_eq!(
                f.db.reserve(&alternate, None),
                Err(ledger::Error::InvalidSlot)
            );
            match action {
                "stop" => assert_eq!(f.db.stop(launch.key).unwrap().status, "cancelled"),
                "revoke" => f.db.revoke_grant(launch.grant).unwrap(),
                _ => {
                    let pin: String =
                        f.db.db
                            .query_row(
                                "SELECT digest FROM pack_members WHERE upstream=?1",
                                [&request.case],
                                |row| row.get(0),
                            )
                            .unwrap();
                    f.db.notify_case(pin.parse().unwrap(), Action::Quarantine, "Leaked answer")
                        .unwrap();
                }
            }
            request.key = activity().unwrap();
            assert!(f.db.reserve(&request, None).is_err());
            assert!(f.db.reserve(&alternate, None).is_err());
            assert!(
                f.db.recorded_trial(&work[1].request, other, work[1].trial)
                    .is_err()
            );
            assert_eq!(f.db.charges(launch.plan).unwrap().unresolved, 7);
            let tx = f.db.write().unwrap();
            let receipt = Settlement {
                job,
                owner: request.owner,
                charge: 3,
                receipt: Digest::text("late receipt"),
                disposition: Disposition::Cancelled,
            };
            settle(&tx, receipt).unwrap();
            settle(&tx, receipt).unwrap();
            tx.commit().unwrap();
            let costs = f.db.charges(launch.plan).unwrap();
            assert_eq!((costs.unresolved, costs.confirmed, costs.active), (0, 3, 0));
            assert_eq!(
                f.db.db
                    .query_row("SELECT count(*) FROM trial_grades", [], |r| r
                        .get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
    }
}
