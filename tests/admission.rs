mod support;
use mdbench::{
    identity::ActivityId,
    pack::registry::Action,
    policy::{
        Denial, Settings,
        ledger::{Charges, Error, Phase, Request},
    },
    store::Store,
};
use rusqlite::{Connection, params};
use std::{
    env, fs,
    io::Read,
    process::{Command, Stdio},
};
use support::Home;

fn id() -> ActivityId {
    ActivityId::new().unwrap()
}
fn sql(home: &Home) -> Connection {
    Connection::open(home.0.join("history/history.db")).unwrap()
}
fn store(home: &Home) -> Store {
    Store::open(&home.0.join("history")).unwrap()
}
fn grant(home: &Home, request: &Request, expires: i64) {
    sql(home)
        .execute(
            "INSERT INTO stage_grants VALUES(?1,?2,?3,?4,2,1,0,0,?5)",
            params![
                request.grant.to_string(),
                request.plan.to_string(),
                i64::from(rustix::process::geteuid().as_raw()),
                expires,
                store(home).partition().unwrap().to_string()
            ],
        )
        .unwrap();
}
fn setup(configure: impl FnOnce(&mut Settings)) -> (Home, Request) {
    let home = Home::new();
    let mut settings = Settings {
        budget: 2,
        ..Settings::default()
    };
    settings.execution.max_cost = Some(1);
    configure(&mut settings);
    fs::write(
        home.0.join("limits.json"),
        serde_json::to_vec(&settings).unwrap(),
    )
    .unwrap();
    let plan = home.json(
        &["plan", "--skill", "-", "--settings", "limits.json"],
        "reviewed",
        0,
    );
    let pin = plan["ids"]["plan"].as_str().unwrap().parse().unwrap();
    let request = Request {
        plan: pin,
        approval: pin,
        grant: id(),
        run: id(),
        condition: 0,
        case: "export-flags".into(),
        repetition: 1,
        phase: Phase::Execution,
        owner: id(),
        key: id(),
    };
    grant(&home, &request, i64::MAX);
    (home, request)
}

#[test]
fn race_child() {
    let Some(path) = env::var_os("MDBENCH_TEST_LEDGER") else {
        return;
    };
    let mut db = Store::open(std::path::Path::new(&path)).unwrap();
    let plan = env::var("PLAN").unwrap().parse().unwrap();
    let request = Request {
        plan,
        approval: plan,
        grant: env::var("GRANT").unwrap().parse().unwrap(),
        run: env::var("RUN").unwrap().parse().unwrap(),
        case: env::var("CASE").unwrap(),
        repetition: 1,
        condition: 0,
        phase: Phase::Execution,
        owner: id(),
        key: id(),
    };
    std::io::stdin().read_exact(&mut [0]).unwrap();
    match db.reserve(&request, None) {
        Ok(r) => assert_eq!(r.maximum, 1),
        Err(Error::Permission(Denial::InsufficientBudget)) => {}
        other => panic!("unexpected race result {other:?}"),
    }
}

#[test]
fn concurrent_processes_share_one_remaining_unit_even_with_different_grants() {
    use std::io::Write;
    let (home, request) = setup(|_| {});
    let mut db = store(&home);
    let first = db.reserve(&request, None).unwrap();
    let conn = sql(&home);
    let (owner, key): (String, String) = conn
        .query_row(
            "SELECT owner,request_key FROM stage_attempts WHERE id=?1",
            [first.id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        (owner, key),
        (request.owner.to_string(), request.key.to_string())
    );
    conn.execute("UPDATE stage_attempts SET state='unresolved'", [])
        .unwrap();
    let other = Request {
        grant: id(),
        ..request.clone()
    };
    grant(&home, &other, i64::MAX);
    let mut children = [
        ("conflicting-rows", request.grant),
        ("retry-budget", other.grant),
    ]
    .map(|(case, grant)| {
        Command::new(env::current_exe().unwrap())
            .args(["--exact", "race_child"])
            .env_clear()
            .env("MDBENCH_TEST_LEDGER", home.0.join("history"))
            .env("PLAN", request.plan.to_string())
            .env("RUN", request.run.to_string())
            .env("GRANT", grant.to_string())
            .env("CASE", case)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    });
    for child in &mut children {
        child.stdin.take().unwrap().write_all(&[1]).unwrap();
    }
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    assert_eq!(
        db.charges(request.plan).unwrap(),
        Charges {
            active: 1,
            unresolved: 1,
            confirmed: 0
        }
    );
    conn.execute(
        "UPDATE stage_attempts SET state='completed',charged=1 WHERE state='reserved'",
        [],
    )
    .unwrap();
    assert_eq!(
        db.charges(request.plan).unwrap(),
        Charges {
            active: 0,
            unresolved: 1,
            confirmed: 1
        }
    );
    let next = Request {
        case: "empty-input".into(),
        key: id(),
        ..request.clone()
    };
    assert_eq!(
        db.reserve(&next, None),
        Err(Error::Permission(Denial::InsufficientBudget))
    );
    conn.execute(
        "UPDATE stage_attempts SET state='released',charged=0 WHERE state='unresolved'",
        [],
    )
    .unwrap();
    assert!(db.reserve(&next, None).is_ok());
}

#[test]
fn claims_and_resource_limits_outlive_new_launch_keys() {
    let (home, request) = setup(|s| s.aggregate.processes = 1);
    let mut db = store(&home);
    db.reserve(&request, None).unwrap();
    let mut next = Request {
        owner: id(),
        key: id(),
        ..request
    };
    assert_eq!(db.reserve(&next, None), Err(Error::Claimed));
    next.case = "partial-writes".into();
    assert_eq!(db.reserve(&next, None), Err(Error::Bound("processes")));
    assert_eq!(db.charges(next.plan).unwrap().active, 1);
    next.condition = 2;
    assert_eq!(db.reserve(&next, None), Err(Error::InvalidSlot));
    next.condition = 0;
    next.phase = Phase::Judging;
    assert_eq!(
        db.reserve(&next, None),
        Err(Error::Permission(Denial::InvalidScope))
    );
}

#[test]
fn unsafe_bounds_and_authority_changes_create_no_claim() {
    let (home, request) = setup(|s| s.execution.max_cost = None);
    assert_eq!(
        store(&home).reserve(&request, None),
        Err(Error::UnknownTariff)
    );
    let (home, request) = setup(|s| s.execution.resources.memory_bytes = u64::MAX);
    assert_eq!(
        store(&home).reserve(&request, None),
        Err(Error::Bound("memory_bytes"))
    );
    let (home, request) = setup(|_| {});
    let mut db = store(&home);
    let c = sql(&home);
    c.execute("UPDATE stage_grants SET expires=1", []).unwrap();
    assert!(db.reserve(&request, None).is_err());
    c.execute("UPDATE stage_grants SET expires=?1,revoked=1", [i64::MAX])
        .unwrap();
    assert!(db.reserve(&request, None).is_err());
    c.execute("UPDATE stage_grants SET revoked=0", []).unwrap();
    let revision = db.review(request.plan).unwrap().candidate.source().revision;
    let case = db
        .pinned_pack(revision, None)
        .unwrap()
        .case_revision(&request.case)
        .unwrap();
    db.notify_case(case, Action::Quarantine, "Unreliable inputs")
        .unwrap();
    assert!(db.reserve(&request, None).is_err());
    assert_eq!(db.charges(request.plan).unwrap(), Charges::default());
    assert_eq!(
        c.query_row("SELECT count(*) FROM run_bindings", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn a_confirmed_judge_charge_limits_execution_in_the_same_plan() {
    let (home, request) = setup(|_| {});
    let mut db = store(&home);
    let c = sql(&home);
    // Synthetic prior stage receipt, without dispatching a judge.
    c.execute(
        "INSERT INTO run_bindings VALUES(?1,?2,0)",
        params![request.run.to_string(), request.plan.to_string()],
    )
    .unwrap();
    c.execute(
        "INSERT INTO stage_attempts VALUES(
        ?1,?2,'retry-budget',1,'judging','policy',1,?3,?4,?5,0,'{}',2,2,'completed')",
        params![
            id().to_string(),
            request.run.to_string(),
            request.grant.to_string(),
            id().to_string(),
            id().to_string()
        ],
    )
    .unwrap();
    assert_eq!(
        db.reserve(&request, None),
        Err(Error::Permission(Denial::InsufficientBudget))
    );
    assert_eq!(db.charges(request.plan).unwrap().confirmed, 2);
}

#[test]
fn an_edit_invalidates_new_runs_but_does_not_change_a_frozen_one() {
    let (home, first) = setup(|_| {});
    let mut db = store(&home);
    let review = db.review(first.plan).unwrap();
    db.reserve(&first, None).unwrap();
    db.edit_draft(review.draft, 1, mdbench::draft::Edit::Remove(2))
        .unwrap();
    let next = Request {
        case: "conflicting-rows".into(),
        key: id(),
        ..first
    };
    assert!(db.reserve(&next, None).is_ok());
    let fresh = Request {
        run: id(),
        key: id(),
        ..next
    };
    assert!(matches!(
        db.reserve(&fresh, None),
        Err(Error::Review(mdbench::plan::review::Error::Stale))
    ));
}

#[test]
fn a_stored_grant_cannot_turn_a_preview_into_provider_access() {
    for i in 0..3 {
        let (home, request) = setup(|settings| {
            settings.budget = 0;
            settings.execution.max_cost = Some(0);
            match i {
                0 => settings.execution.recipient = "provider.invalid".into(),
                1 => settings.execution.agent = "codex-offline".into(),
                _ => settings.execution.model = "unresolved-alias".into(),
            }
        });
        let id = request.plan.to_string();
        let review = home.json(&["review", &id], "", 0);
        assert!(
            review["data"]["launch_blocked"]
                .to_string()
                .contains("Preview only")
        );
        home.json(&["grant", "template", &id], "", 2);
        let mut db = store(&home);
        assert_eq!(
            db.reserve(&request, None),
            Err(Error::Permission(Denial::InvalidScope))
        );
        home.json(
            &[
                "run",
                &id,
                "--approve",
                &id,
                "--grant",
                &request.grant.to_string(),
                "--request",
                "denied",
            ],
            "",
            2,
        );
        let c = sql(&home);
        for table in ["stage_attempts", "run_bindings", "requests", "history"] {
            assert_eq!(
                c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
    }
}
