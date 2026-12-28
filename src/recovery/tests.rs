use super::*;
use crate::{draft::Setup, runtime::tests::Fixture};
use std::{env, os::unix::process::ExitStatusExt, process::Command};

fn fixture() -> Fixture {
    Fixture::with_setup(Setup {
        count: 1,
        ..Setup::default()
    })
}

pub(crate) fn crash(point: &str) {
    if env::var("MDB_TEST_CRASH").as_deref() == Ok(point)
        && env::var_os("MDB_TEST_CHILD_DIR").is_some()
    {
        use rustix::process::{Signal, getpid, kill_process};
        kill_process(getpid(), Signal::KILL).unwrap();
    }
}

#[test]
fn crash_child() {
    let Some(dir) = env::var_os("MDB_TEST_CHILD_DIR") else {
        return;
    };
    let mut db = Store::open(Path::new(&dir)).unwrap();
    let plan = env::var("MDB_TEST_PLAN").unwrap().parse().unwrap();
    let grant = env::var("MDB_TEST_GRANT").unwrap().parse().unwrap();
    db.launch(&Launch {
        plan,
        approval: plan,
        grant,
        key: "attempt",
    })
    .unwrap();
    panic!("Expected SIGKILL");
}

fn kill_at(point: &str) -> (Fixture, ActivityId) {
    let f = fixture();
    let child = Command::new(env::current_exe().unwrap())
        .args(["--exact", "run::recovery::tests::crash_child"])
        .env_clear()
        .env("MDB_TEST_CHILD_DIR", &f.dir)
        .env("MDB_TEST_CRASH", point)
        .env("MDB_TEST_PLAN", f.request.plan.to_string())
        .env("MDB_TEST_GRANT", f.request.grant.to_string())
        .output()
        .unwrap();
    assert_eq!(child.status.signal(), Some(9), "{:?}", child);
    let run = f.db.lookup("attempt").unwrap().runs[0];
    (f, run)
}

#[test]
fn abandoned_lock_is_required_and_wrong_runtime_handles_fail_closed() {
    let f = fixture();
    let launch = Launch {
        key: "live",
        plan: f.request.plan,
        approval: f.request.plan,
        grant: f.request.grant,
    };
    let (lock, work) =
        f.db.freeze(&launch, request_id("live").unwrap())
            .unwrap()
            .unwrap();
    let run = work[0].request.run;
    f.db.db
        .execute("UPDATE coordinators SET heartbeat=0", [])
        .unwrap();
    let mut other = Store::open(&f.dir).unwrap();
    assert!(other.reconcile(run).is_err());
    assert_eq!(other.lookup("live").unwrap().status, "active");
    other.reserve(&work[0].request, None).unwrap();
    drop(lock);
    other
        .db
        .execute("UPDATE runtime_handles SET label='foreign'", [])
        .unwrap();
    assert!(other.reconcile(run).is_err());
    assert_eq!(other.lookup("live").unwrap().status, "active");
}

#[test]
fn process_loss_preserves_ambiguous_delivery_until_one_final_receipt() {
    for point in ["committed", "sent"] {
        let (mut f, run) = kill_at(point);
        f.db.db
            .execute("UPDATE stage_attempts SET maximum=5", [])
            .unwrap();
        for _ in 0..2 {
            let state = f.db.reconcile(run).unwrap();
            assert_eq!(state.pending.len(), 1);
            assert_eq!(state.pending[0].maximum, 5);
            assert!(state.approval().is_err());
            assert_eq!(f.db.charges(state.plan).unwrap().unresolved, 5);
        }
        let tx = f.db.write().unwrap();
        let (job, owner): (String, String) = tx
            .query_row("SELECT id,owner FROM stage_attempts", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        let final_receipt = Settlement {
            job: job.parse().unwrap(),
            owner: owner.parse().unwrap(),
            receipt: Digest::text("provider/status"),
            charge: 2,
            disposition: Disposition::Cancelled,
        };
        settle(&tx, final_receipt).unwrap();
        settle(&tx, final_receipt).unwrap();
        tx.commit().unwrap();
        let view = f.db.reconcile(run).unwrap();
        assert!(view.pending.is_empty() && view.remaining.is_empty());
        assert_eq!(f.db.charges(view.plan).unwrap().confirmed, 2);
        assert_eq!(count(&f.db, "stage_attempts"), 1);
    }
}

fn count(db: &Store, table: &str) -> i64 {
    db.db
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn two_continuations_cannot_repeat_saved_work_or_take_over_the_same_slot() {
    for point in ["before", "saved"] {
        let (f, run) = kill_at(point);
        let state = f.db.reconcile(run).unwrap();
        assert_eq!(state.remaining.len(), 1);
        if point == "saved" {
            for focus in [None, Some((1, 1))] {
                let summary = f.db.inspect(run, focus).unwrap();
                let trial = &summary.cases[0].trials[0];
                assert_eq!(trial.reason, Some("Answer saved, grading incomplete"));
                assert_eq!(trial.attempts[0].output.is_some(), focus.is_some());
            }
        }
        let approval = state.approval().unwrap();
        assert_eq!(state.remaining[0].grade_only.is_some(), point == "saved");
        let mut a = Store::open(&f.dir).unwrap();
        let mut b = Store::open(&f.dir).unwrap();
        let start = std::sync::Barrier::new(2);
        let grant = f.request.grant;
        let attempt = |db: &mut Store, key: &str| {
            start.wait();
            db.continue_run(
                run,
                &Launch {
                    key,
                    plan: state.plan,
                    approval,
                    grant,
                },
                &AtomicBool::new(false),
            )
        };
        std::thread::scope(|scope| {
            let one = scope.spawn(|| attempt(&mut a, "first"));
            let two = attempt(&mut b, "second");
            let first = one.join().unwrap();
            assert_ne!(
                first.is_ok(),
                two.is_ok(),
                "{:?}, {:?}",
                first.as_ref().err(),
                two.as_ref().err()
            );
            assert_eq!(first.or(two).unwrap().status, "complete");
        });
        assert_eq!(
            count(&f.db, "stage_attempts"),
            if point == "saved" { 1 } else { 2 }
        );
        assert_eq!(count(&f.db, "trial_grades"), 1);
        assert_eq!(count(&f.db, "trial_outputs"), 1);
        assert_eq!(
            count(&f.db, "grade_recoveries"),
            i64::from(point == "saved")
        );
        assert_eq!(f.db.lookup("attempt").unwrap().status, "failed");
        assert_eq!(f.db.inspect(run, None).unwrap().trials.observed(), 1);
    }
}

#[test]
fn in_place_restore_cannot_recreate_authority_or_start_a_saved_queue() {
    use std::os::unix::fs::MetadataExt;
    let mut f = fixture();
    let launch = Launch {
        key: "original",
        plan: f.request.plan,
        approval: f.request.plan,
        grant: f.request.grant,
    };
    let (lock, work) =
        f.db.freeze(&launch, request_id(launch.key).unwrap())
            .unwrap()
            .unwrap();
    let run = work[0].request.run;
    let backup = f.dir.join("before-charge.db");
    f.db.db
        .backup(
            rusqlite::MAIN_DB,
            &backup,
            None::<fn(rusqlite::backup::Progress)>,
        )
        .unwrap();
    let request = &work[0].request;
    let job = f.db.reserve(request, None).unwrap().id;
    f.db.db
        .execute("UPDATE stage_attempts SET maximum=7,state='sent'", [])
        .unwrap();
    let tx = f.db.write().unwrap();
    settle(
        &tx,
        Settlement {
            job,
            owner: request.owner,
            charge: 4,
            receipt: Digest::text("receipt"),
            disposition: Disposition::Cancelled,
        },
    )
    .unwrap();
    store::commit_authority(tx).unwrap();
    assert_eq!(f.db.charges(launch.plan).unwrap().confirmed, 4);
    drop(lock);
    // Close the last live SQLite connection before overwriting this test file.
    let other = Store::open(&f.dir.join("independent")).unwrap();
    drop(std::mem::replace(&mut f.db, other));
    let target = f.dir.join("history.db");
    let inode = target.metadata().unwrap().ino();
    std::fs::write(&target, std::fs::read(backup).unwrap()).unwrap();
    assert_eq!(inode, target.metadata().unwrap().ino());
    let mut restored = Store::open(&f.dir).unwrap();
    assert!(restored.read_only());
    assert_eq!(restored.inspect(run, None).unwrap().trials.observed(), 0);
    assert!(restored.reconcile(run).is_err());
    assert!(restored.reserve(request, None).is_err());
    assert!(
        restored
            .launch(&Launch {
                key: "new",
                ..launch
            })
            .is_err()
    );
    assert_eq!(count(&restored, "stage_attempts"), 0);
}

#[test]
fn restoring_both_files_or_a_pre_edit_database_cannot_revive_a_grant() {
    for restore_stamp in [false, true] {
        let mut f = Fixture::new();
        let stamp = f.dir.join("history.authority");
        let previous = std::fs::read(&stamp).unwrap();
        let copy = f.dir.join("old.db");
        f.db.db
            .backup(
                rusqlite::MAIN_DB,
                &copy,
                None::<fn(rusqlite::backup::Progress)>,
            )
            .unwrap();
        if restore_stamp {
            f.db.revoke_grant(f.request.grant).unwrap();
        } else {
            let plan = f.db.review(f.request.plan).unwrap();
            f.db.edit_draft(plan.draft, 1, crate::draft::Edit::Remove(2))
                .unwrap();
        }
        let other = Store::open(&f.dir.join("independent")).unwrap();
        drop(std::mem::replace(&mut f.db, other));
        std::fs::write(f.dir.join("history.db"), std::fs::read(&copy).unwrap()).unwrap();
        if restore_stamp {
            std::fs::write(stamp, previous).unwrap();
        }
        let mut restored = Store::open(&f.dir).unwrap();
        assert!(restored.read_only());
        assert!(restored.reserve(&f.request, None).is_err());
        assert_eq!(count(&restored, "stage_attempts"), 0);
    }
}

#[test]
fn legacy_recovery_can_check_receipts_but_never_dispatch_the_old_queue() {
    let (mut f, run) = kill_at("saved");
    f.db.db
        .execute_batch(
            "DROP TABLE skill_scores; DROP TABLE skill_checks; DROP TABLE authoring_model; DROP TABLE skill_reviews; DROP VIEW next_history_number; DROP VIEW all_history; DROP TABLE report_snapshots; DROP TABLE draft_recoveries; DROP TABLE authored_selections; DROP TABLE validation_evidence; DROP TABLE draft_controls; DROP TRIGGER interrupt_draft; DROP TABLE author_publications; DROP TABLE author_slots; DROP TABLE draft_attempts; DROP TABLE author_drafts; DROP TABLE author_inputs; DROP TABLE author_plans; DROP TRIGGER record_dispatch; DROP TABLE dispatch_log; DROP TABLE comparison_groups; DROP TABLE run_provenance; DROP TABLE revised_grades; DROP TABLE grade_slots; DROP TABLE grade_sets; DROP TABLE judgments; DROP TABLE judgment_limits; DROP TABLE trial_findings; DROP TABLE judge_projections; DROP TABLE verification_summaries; DROP TABLE legacy_owners; DROP TABLE authority_generation; PRAGMA user_version=14;",
        )
        .unwrap();
    let other = Store::open(&f.dir.join("independent")).unwrap();
    drop(std::mem::replace(&mut f.db, other));
    std::fs::remove_file(f.dir.join("history.authority")).unwrap();
    let mut db = Store::open(&f.dir).unwrap();
    let view = db.reconcile(run).unwrap();
    assert!(view.pending.is_empty());
    assert_eq!(count(&db, "stage_grants WHERE revoked=0"), 0);
    let fresh = ActivityId::new().unwrap();
    db.db.execute(
        "INSERT INTO stage_grants SELECT ?1,plan,principal,expires,ceiling,execution,judging,0,?2
         FROM stage_grants WHERE id=?3",
        rusqlite::params![fresh.to_string(),db.partition().unwrap().to_string(),f.request.grant.to_string()],
    ).unwrap();
    assert_eq!(count(&db, "stage_grants WHERE revoked=0"), 1);
    for (key, grant) in [("revoked", f.request.grant), ("fresh", fresh)] {
        let launch = Launch {
            key,
            plan: view.plan,
            approval: view.approval().unwrap(),
            grant,
        };
        assert!(
            db.continue_run(run, &launch, &AtomicBool::new(false))
                .is_err()
        );
    }
    assert_eq!(count(&db, "stage_attempts"), 1);
}
