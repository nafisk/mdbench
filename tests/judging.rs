mod support;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
};
use support::Home;

fn grant(home: &Home, plan: &str, limit: u32) -> String {
    let mut policy = home.json(&["grant", "template", plan], "", 0)["data"]["policy"].clone();
    policy["expires"] = json!(4102444800_i64);
    policy["max_judgments"] = json!(limit);
    let path = home.0.join("history/operator/judge.json");
    fs::write(&path, policy.to_string()).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let output = home
        .command()
        .current_dir(home.0.join("work"))
        .args(["grant", "apply", "--file", path.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["ids"]["grant"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn judge_quota_resume_reuses_the_checkpoint_without_rerunning_any_checks() {
    let home = Home::new();
    let review = home.json(
        &[
            "plan",
            "--pack",
            "cli-judged",
            "--tests",
            "1",
            "--skill",
            "-",
        ],
        "hidden-marker",
        0,
    );
    let plan = review["ids"]["plan"].as_str().unwrap();
    assert_eq!(review["data"]["review"]["estimate"]["judge_attempts"], 1);
    fs::DirBuilder::new()
        .mode(0o700)
        .create(home.0.join("history/operator"))
        .unwrap();
    fs::create_dir(home.0.join("work")).unwrap();
    let run = |id: &str, key: &str, limit, code| {
        home.json(
            &[
                "run",
                id,
                "--approve",
                id,
                "--grant",
                &grant(&home, plan, limit),
                "--request",
                key,
            ],
            "",
            code,
        )
    };
    let partial = run(plan, "first", 0, 3);
    assert!(
        partial["data"]["receipt"]["reason"]
            .as_str()
            .unwrap()
            .contains("Judge allowance")
    );
    let db = rusqlite::Connection::open(home.0.join("history/history.db")).unwrap();
    let count = |table: &str| {
        db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
    };
    assert_eq!(count("stage_attempts"), 1);
    assert_eq!(count("trial_findings"), 1);
    assert_eq!(count("trial_grades"), 0);
    let next = home.json(&["plan", "--continue", "1"], "", 0);
    let id = next["ids"]["plan"].as_str().unwrap();
    assert!(next["data"]["progress"]["remaining"][0]["grade_only"].is_string());
    db.execute_batch("CREATE TRIGGER no_repeat BEFORE INSERT ON trial_findings BEGIN SELECT RAISE(ABORT,'repeated verification'); END;
        CREATE TRIGGER no_replay BEFORE INSERT ON artifacts BEGIN SELECT RAISE(ABORT,'repeated evidence'); END;").unwrap();
    let result = run(id, "grade", 1, 0);
    assert_eq!(
        result["data"]["results"][0]["cases"][0]["trials"][0]["score"],
        9
    );
    assert_eq!(count("trial_findings"), 1);
    assert_eq!(count("stage_attempts WHERE stage='execution'"), 1);
    assert_eq!(count("stage_attempts WHERE stage='judging'"), 1);
    assert_eq!(count("judge_projections"), 1);
    assert_eq!(count("judgments"), 1);
    let after = home.json(&["show", "1", "--case", "1"], "", 0);
    let checks =
        &after["data"]["cases"][0]["trials"][0]["attempts"][0]["outcome"]["grade"]["checks"];
    assert_eq!(checks[1]["rating"]["met"], true);
    assert_eq!(checks[5]["rating"]["met"], false);
    assert!(checks[5]["rating"]["reason"].is_string());
    let plain = home.json(&["plan", "--skill", "-"], "hidden-marker", 0);
    assert_eq!(plain["data"]["review"]["estimate"]["judge_attempts"], 0);
}

fn original(count: &str) -> (Home, rusqlite::Connection) {
    let home = Home::new();
    let plan = home.json(
        &[
            "plan",
            "--pack",
            "cli-judged",
            "--tests",
            count,
            "--skill",
            "-",
        ],
        "hidden-marker",
        0,
    );
    let id = plan["ids"]["plan"].as_str().unwrap();
    fs::DirBuilder::new()
        .mode(0o700)
        .create(home.0.join("history/operator"))
        .unwrap();
    fs::create_dir(home.0.join("work")).unwrap();
    let g = grant(&home, id, 1);
    home.json(
        &[
            "run",
            id,
            "--approve",
            id,
            "--grant",
            &g,
            "--request",
            "original",
        ],
        "",
        0,
    );
    let mut settings = plan["data"]["review"]["settings"].clone();
    for key in ["judge", "projection"] {
        settings[key]["model"] = json!("simulation-judge-v2");
    }
    fs::write(home.0.join("grading.json"), settings.to_string()).unwrap();
    let db = rusqlite::Connection::open(home.0.join("history/history.db")).unwrap();
    (home, db)
}

const REGRADE: &[&str] = &["plan", "--regrade", "1", "--settings", "grading.json"];

#[test]
fn partial_set_has_no_fallback_and_same_evidence_is_charged_once() {
    let (home, db) = original("10");
    let review = home.json(REGRADE, "", 0);
    let plan = review["ids"]["plan"].as_str().unwrap();
    let set = review["ids"]["grade_set"].as_str().unwrap();
    assert_eq!(
        home.json(&["review", plan], "", 0)["data"]["review"]["estimate"]["execution_attempts"],
        0
    );
    let policy = home.json(&["grant", "template", plan], "", 0);
    assert_eq!(policy["data"]["policy"]["stages"], json!(["judging"]));
    let zero = grant(&home, plan, 0);
    home.json(
        &[
            "run",
            plan,
            "--approve",
            plan,
            "--grant",
            &zero,
            "--request",
            "partial",
        ],
        "",
        3,
    );
    let partial = home.json(&["show", "1", "--grade-set", set], "", 0);
    let diff = home.json(
        &["compare", "1", "--against", "1", "--grade-set", set],
        "",
        0,
    );
    assert_eq!(diff["ids"]["grade_set"], set);
    assert!(diff["data"]["delta"].is_null());
    assert_eq!(diff["data"]["candidate"]["trials"]["observed"], 9);
    assert_eq!(diff["data"]["baseline"]["trials"]["observed"], 10);
    let rows = partial["data"]["cases"].as_array().unwrap();
    assert_eq!(rows.iter().filter(|r| r["average"].is_string()).count(), 9);
    assert!(rows[0]["trials"][0]["score"].is_null());
    assert!(rows[0]["trials"][0]["attempts"][0]["outcome"].is_null());
    let g = grant(&home, plan, 1);
    let run = |key: &str| {
        let out = home.json(
            &[
                "run",
                plan,
                "--approve",
                plan,
                "--grant",
                &g,
                "--request",
                key,
            ],
            "",
            0,
        );
        assert_eq!(out["ids"]["grade_set"], set);
        assert_eq!(
            out["data"]["results"][0]["cases"][0]["trials"][0]["score"],
            6
        );
    };
    std::thread::scope(|s| {
        s.spawn(|| run("race-a"));
        s.spawn(|| run("race-b"));
    });
    run("race-b");
    run("after-low-score");
    let changes = home.json(
        &["compare", "1", "--against", "1", "--against-grade-set", set],
        "",
        0,
    );
    assert!(
        changes["data"]["reasons"]
            .as_array()
            .unwrap()
            .contains(&json!("Different grading policy"))
    );
    assert!(changes["data"]["delta"].is_null());
    let original = home.json(&["show", "1"], "", 0);
    assert_eq!(original["data"]["cases"][0]["trials"][0]["score"], 9);
    let revised = home.json(&["show", "1", "--grade-set", set, "--case", "1"], "", 0);
    assert_ne!(
        revised["data"]["grading_policy"],
        original["data"]["grading_policy"]
    );
    assert_eq!(revised["data"]["cases"][0]["trials"][0]["score"], 6);
    let count = |query: &str| {
        db.query_row(&format!("SELECT count(*) FROM {query}"), [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
    };
    assert_eq!(count("stage_attempts WHERE stage='execution'"), 10);
    assert_eq!(count("revised_grades"), 10);
    assert_eq!(count("grade_sets"), 1);
    assert_eq!(
        count(
            "revised_grades g JOIN judge_projections p ON p.job=g.judge JOIN attempt_receipts r ON r.job=p.job"
        ),
        1
    );
    assert_eq!(count("stage_grants WHERE judging=1 AND execution=0"), 2);
    assert!(
        db.execute("UPDATE revised_grades SET digest='changed'", [])
            .is_err()
    );
}

#[test]
fn missing_starter_blocks_reverification_only_and_lost_patch_blocks_both() {
    let (home, db) = original("1");
    let again = [REGRADE, &["--reverify"]].concat();
    db.execute_batch("DROP TRIGGER immutable_asset; UPDATE pack_files SET body='changed' WHERE path='conflicting-rows/task.md';").unwrap();
    home.json(&["plan", "--from", "1", "--rerun"], "", 0);
    let replay = home.json(&again, "", 0);
    db.execute(
        "UPDATE pack_files SET body='changed' WHERE path='export-flags/export.py'",
        [],
    )
    .unwrap();
    let blocked = home.json(&again, "", 2);
    assert!(
        blocked["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("starter")
    );
    let review = home.json(REGRADE, "", 0);
    assert_eq!(replay["ids"]["grade_set"], review["ids"]["grade_set"]);
    let id = review["ids"]["plan"].as_str().unwrap();
    let g = grant(&home, id, 1);
    home.json(
        &[
            "run",
            id,
            "--approve",
            id,
            "--grant",
            &g,
            "--request",
            "saved",
        ],
        "",
        0,
    );
    db.execute(
        "UPDATE artifacts SET body='corrupt' WHERE id IN (SELECT answer FROM trial_outputs)",
        [],
    )
    .unwrap();
    assert_eq!(home.json(REGRADE, "", 2)["errors"][0]["code"], "evidence");
}

#[test]
fn changes_to_operational_limits_do_not_buy_another_rating() {
    let (home, db) = original("2");
    let review = home.json(REGRADE, "", 0);
    let draft = review["data"]["review"]["draft"].as_str().unwrap();
    home.json(
        &[
            "draft",
            "edit",
            draft,
            "--at-revision",
            "1",
            "--remove",
            "2",
        ],
        "",
        0,
    );
    let id = review["ids"]["plan"].as_str().unwrap();
    let g = grant(&home, id, 1);
    home.json(
        &[
            "run",
            id,
            "--approve",
            id,
            "--grant",
            &g,
            "--request",
            "score",
        ],
        "",
        0,
    );
    let mut settings = review["data"]["review"]["settings"].clone();
    settings["judge"]["retries"] = json!(2);
    settings["projection"]["bytes"] = json!(8192);
    fs::write(home.0.join("grading.json"), settings.to_string()).unwrap();
    let replay = home.json(&[REGRADE, &["--reverify"]].concat(), "", 0);
    assert_eq!(replay["ids"]["grade_set"], review["ids"]["grade_set"]);
    let next = replay["ids"]["plan"].as_str().unwrap();
    assert_ne!(id, next);
    let zero = grant(&home, next, 0);
    let result = home.json(
        &[
            "run",
            next,
            "--approve",
            next,
            "--grant",
            &zero,
            "--request",
            "again",
        ],
        "",
        0,
    );
    assert_eq!(
        result["data"]["results"][0]["cases"][0]["trials"][0]["score"],
        6
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM judgments", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
}

#[test]
fn a_terminal_judge_error_is_visible_and_cannot_be_retried_for_points() {
    let (home, db) = original("1");
    // Inject the settled outcome of a failed judge without changing the
    // successfully captured execution or the original verification receipt.
    db.execute_batch(
        "DELETE FROM trial_grades;
        UPDATE stage_attempts SET state='failed' WHERE stage='judging';
        UPDATE attempt_receipts SET disposition='\"malformed\"' WHERE job IN
            (SELECT id FROM stage_attempts WHERE stage='judging');
        UPDATE requests SET status='partial';",
    )
    .unwrap();
    let view = home.json(&["show", "1", "--case", "1"], "", 0);
    let trial = &view["data"]["cases"][0]["trials"][0];
    assert_eq!(trial["judging"][0]["state"], "failed");
    assert_eq!(trial["reason"], "Judge returned an invalid rating");
    home.json(&["plan", "--continue", "1"], "", 2);
}

#[test]
fn comparisons_follow_the_judgments_actual_limits() {
    let (h, _) = original("1");
    let review = h.json(REGRADE, "", 0);
    let plan = review["ids"]["plan"].as_str().unwrap();
    let key = review["ids"]["grade_set"].as_str().unwrap();
    let g = grant(&h, plan, 0);
    h.json(
        &[
            "run",
            plan,
            "--approve",
            plan,
            "--grant",
            &g,
            "--request",
            "empty",
        ],
        "",
        3,
    );
    let mut settings = review["data"]["review"]["settings"].clone();
    settings["judge"]["retries"] = json!(2);
    fs::write(h.0.join("grading.json"), settings.to_string()).unwrap();
    let updated = h.json(REGRADE, "", 0);
    let new_id = updated["ids"]["plan"].as_str().unwrap();
    let g = grant(&h, new_id, 1);
    h.json(
        &[
            "run",
            new_id,
            "--approve",
            new_id,
            "--grant",
            &g,
            "--request",
            "finish",
        ],
        "",
        0,
    );
    let result = h.json(
        &[
            "compare",
            "1",
            "--against",
            "1",
            "--grade-set",
            key,
            "--against-grade-set",
            key,
        ],
        "",
        0,
    );
    let controls: mdbench::compare::Controls =
        serde_json::from_value(updated["data"]["review"]["comparison"].clone()).unwrap();
    assert_eq!(
        result["data"]["candidate"]["controls"],
        json!(controls.fingerprint().unwrap())
    );
    assert_eq!(result["data"]["delta"]["amount"], "0.0");
}

#[test]
fn damaged_environment_refuses_reverification_without_new_work() {
    let (home, db) = original("1");
    let again = [REGRADE, &["--reverify"]].concat();
    let plan = home.json(&again, "", 0);
    let id = plan["ids"]["plan"].as_str().unwrap();
    let g = grant(&home, id, 1);
    let count = || {
        [
            "stage_attempts",
            "grade_sets",
            "revised_grades",
            "judgments",
        ]
        .map(|table| {
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        })
    };
    let before = count();
    db.execute_batch("DROP TRIGGER immutable_asset").unwrap();
    assert!(
        db.execute(
            "UPDATE pack_files SET body='damaged' WHERE path='environment.md'",
            []
        )
        .unwrap()
            > 0
    );
    let denied = home.json(&again, "", 2);
    assert!(denied["errors"].to_string().contains("environment"));
    let blocked = home.json(
        &[
            "run",
            id,
            "--approve",
            id,
            "--grant",
            &g,
            "--request",
            "stale-environment",
        ],
        "",
        2,
    );
    assert_eq!(blocked["errors"][0]["code"], "verifier_assets");
    assert_eq!(blocked["errors"], denied["errors"]);
    assert_eq!(count(), before);
    home.json(REGRADE, "", 0);
    assert_eq!(
        home.json(&["show", "1"], "", 0)["data"]["cases"][0]["trials"][0]["score"],
        9
    );
}
