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
