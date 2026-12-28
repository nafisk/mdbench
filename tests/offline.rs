mod support;
use mdbench::policy::Settings;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
};
use support::Home;

struct Run {
    home: Home,
    plan: String,
    draft: String,
    grant: String,
}
impl Run {
    fn new(compare: bool, limit: u64, count: &str) -> Self {
        Self::with_workers(compare, limit, count, None)
    }

    fn with_workers(compare: bool, limit: u64, count: &str, workers: Option<&str>) -> Self {
        let home = Home::new();
        let mut settings = Settings::default();
        settings.execution.resources.output_bytes = limit;
        fs::write(
            home.0.join("limits.json"),
            serde_json::to_vec(&settings).unwrap(),
        )
        .unwrap();
        let mut args = vec![
            "plan",
            "--skill",
            "-",
            "--settings",
            "limits.json",
            "--tests",
            count,
        ];
        if let Some(n) = workers {
            args.extend(["--workers", n]);
        }
        if compare {
            args.push("--compare-without-skill");
        }
        let result = home.json(&args, "hidden-marker", 0);
        let plan = result["ids"]["plan"].as_str().unwrap().to_owned();
        let draft = result["ids"]["draft"].as_str().unwrap().to_owned();
        let mut policy = home.json(&["grant", "template", &plan], "", 0)["data"]["policy"].clone();
        policy["expires"] = json!(4102444800_i64);
        let directory = home.0.join("history/operator");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .unwrap();
        let path = directory.join("local.json");
        fs::write(&path, policy.to_string()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let work = home.0.join("work");
        fs::create_dir(&work).unwrap();
        let result = home
            .command()
            .current_dir(&work)
            .args(["grant", "apply", "--file", path.to_str().unwrap(), "--json"])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let grant = serde_json::from_slice::<Value>(&result.stdout).unwrap()["ids"]["grant"]
            .as_str()
            .unwrap()
            .to_owned();
        Self {
            home,
            plan,
            draft,
            grant,
        }
    }
    fn args(&self) -> [&str; 8] {
        [
            "run",
            &self.plan,
            "--grant",
            &self.grant,
            "--approve",
            &self.plan,
            "--request",
            "request-42",
        ]
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.home.0.join("history/history.db")).unwrap()
    }
    fn count(&self, table: &str) -> i64 {
        self.db()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}

#[test]
fn saved_comparison_reopens_offline_and_repeated_requests_dispatch_nothing() {
    let run = Run::new(true, 1048576, "2");
    let result = run.home.json(&run.args(), "", 0);
    assert_eq!(result["data"]["receipt"]["status"], "complete");
    assert_eq!(result["ids"]["runs"].as_array().unwrap().len(), 2);
    assert_eq!(
        result["data"]["results"][0]["trials"],
        json!({"observed":2,"planned":2})
    );
    assert!(result["data"]["results"][1]["run"]["skill"].is_null());
    assert_eq!(
        result["data"]["results"][0]["run"]["suite"],
        result["data"]["results"][1]["run"]["suite"]
    );
    assert_eq!(run.count("launch_slots"), 4);
    assert_eq!(run.count("stage_attempts"), 4);
    let id = result["ids"]["runs"][0].as_str().unwrap();
    run.db().execute("DELETE FROM active_packs", []).unwrap();
    let shown = run
        .home
        .json(&["show", id, "--case", "01", "--trial", "1"], "", 0);
    assert_eq!(shown["data"]["run"]["simulated"], true);
    assert_eq!(shown["data"]["cases"][0]["trials"][0]["score"], 9);
    let attempt = &shown["data"]["cases"][0]["trials"][0]["attempts"][0];
    assert!(
        attempt["output"]["text"]
            .as_str()
            .unwrap()
            .starts_with("--- a/export.py")
    );
    assert_eq!(
        attempt["outcome"]["grade"]["checks"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    assert_eq!(
        run.home.json(&["list"], "", 0)["data"]["runs"][0]["number"],
        2
    );
    assert_eq!(run.home.json(&["show", "1"], "", 0)["ids"]["run"], id);
    assert_eq!(run.home.json(&run.args(), "", 0), result);
    assert_eq!(
        run.home.json(&["request", "show", "request-42"], "", 0)["ids"],
        result["ids"]
    );
    let mut changed = run.args();
    changed[3] = "00000000000000000000000000000000";
    assert_eq!(
        run.home.json(&changed, "", 2)["errors"][0]["code"],
        "conflict"
    );
    assert_eq!(run.count("stage_attempts"), 4);
}

#[test]
fn stale_approval_cannot_create_a_run() {
    let run = Run::new(false, 1048576, "3");
    run.home.json(
        &[
            "draft",
            "edit",
            &run.draft,
            "--at-revision",
            "1",
            "--remove",
            "2",
        ],
        "",
        0,
    );
    run.home.json(&run.args(), "", 2);
    assert_eq!(run.count("requests"), 0);
    assert_eq!(run.count("history"), 0);
    assert_eq!(run.count("stage_attempts"), 0);
}

#[test]
fn edits_racing_launch_can_only_change_a_future_selection() {
    let run = Run::new(false, 1048576, "4");
    let mut start = run.home.command();
    let running = start.args(run.args()).arg("--json").spawn().unwrap();
    let edit = run
        .home
        .command()
        .args([
            "draft",
            "edit",
            &run.draft,
            "--at-revision",
            "1",
            "--remove",
            "2",
            "--json",
        ])
        .spawn()
        .unwrap();
    let launched = running.wait_with_output().unwrap();
    let updated = edit.wait_with_output().unwrap();
    assert!(updated.status.success());
    match launched.status.code() {
        Some(0) => {
            assert_eq!(run.count("trial_grades"), 4);
            let shown = run.home.json(&["show", "1"], "", 0);
            assert_eq!(shown["data"]["cases"].as_array().unwrap().len(), 4);
            assert_eq!(shown["data"]["cases"][1]["id"], "conflicting-rows");
        }
        Some(2) => {
            assert_eq!(run.count("history"), 0);
            assert_eq!(run.count("stage_attempts"), 0);
        }
        other => panic!("unexpected launch {other:?}"),
    }
}

#[test]
fn ungraded_answers_and_incomplete_status_survive_restart() {
    let run = Run::new(false, 400, "1");
    let failed = run.home.json(&run.args(), "", 4);
    assert_eq!(failed["data"]["receipt"]["status"], "failed");
    let saved = run.home.json(&["show", "1", "--case", "1"], "", 0);
    let trial = &saved["data"]["cases"][0]["trials"][0];
    assert!(trial["score"].is_null());
    assert_eq!(trial["reason"], "Verifier output limit exceeded");
    assert_eq!(trial["attempts"][0]["outcome"]["observation"], "truncated");
    assert!(trial["attempts"][0]["output"]["text"].is_string());
    assert_eq!(run.home.json(&run.args(), "", 4), failed);
    // Status lookup alone must never dispatch work.
    for (status, code) in [("partial", 3), ("cancelled", 130)] {
        run.db()
            .execute("UPDATE requests SET status=?1", [status])
            .unwrap();
        assert_eq!(run.home.json(&run.args(), "", code)["status"], status);
        assert_eq!(
            run.home.json(&["request", "show", "request-42"], "", 0)["data"]["receipt"]["status"],
            status
        );
    }
    assert_eq!(run.count("stage_attempts"), 1);
}

#[test]
fn a_racing_duplicate_creates_one_group() {
    let run = Run::new(false, 1048576, "2");
    let jobs = [0, 1].map(|_| {
        run.home
            .command()
            .args(run.args())
            .arg("--json")
            .spawn()
            .unwrap()
    });
    let outputs = jobs.map(|p| p.wait_with_output().unwrap());
    assert!(outputs.iter().any(|o| o.status.success()));
    let ids = outputs.map(|o| {
        assert!(matches!(o.status.code(), Some(0 | 3)));
        serde_json::from_slice::<Value>(&o.stdout).unwrap()["ids"].clone()
    });
    assert_eq!(ids[0], ids[1]);
    assert_eq!(run.count("history"), 1);
    assert_eq!(run.count("trial_outputs"), 2);
}

#[test]
fn plans_and_regrades_report_the_same_invalid_settings() {
    let h = Home::new();
    fs::write(h.0.join("settings.json"), r#"{"budget":"invalid"}"#).unwrap();
    for kind in [["--skill", "-"], ["--regrade", "1"]] {
        let result = h.json(
            &["plan", kind[0], kind[1], "--settings", "settings.json"],
            "Use plain language",
            2,
        );
        assert_eq!(result["errors"][0]["code"], "settings");
    }
}

#[test]
fn ten_distinct_results_produce_an_average_and_full_coverage() {
    let run = Run::new(false, 1048576, "10");
    let response = run.home.json(&run.args(), "", 0);
    let report = &response["data"]["results"][0];
    assert_eq!(report["tests"], json!({"observed":10,"planned":10}));
    assert_eq!(report["trials"], json!({"observed":10,"planned":10}));
    let cases = report["cases"].as_array().unwrap();
    let expected = [
        ("export-flags", 9),
        ("conflicting-rows", 4),
        ("retry-budget", 9),
        ("partial-writes", 9),
        ("unicode-labels", 6),
        ("stream-resume", 9),
        ("duplicate-events", 9),
        ("empty-input", 9),
        ("atomic-export", 9),
        ("interrupted-import", 9),
    ];
    assert_eq!(cases.len(), expected.len());
    for (row, (id, score)) in cases.iter().zip(expected) {
        assert_eq!(row["id"], id);
        assert_eq!(row["trials"][0]["score"], score, "{id}");
    }
    assert_eq!(report["average"], "8.2");
    let sum: u64 = cases
        .iter()
        .map(|row| row["trials"][0]["score"].as_u64().unwrap())
        .sum();
    assert_eq!(report["average"], format!("{}.{}", sum / 10, sum % 10));
    let shown = run.home.output(&["show", "1"], "");
    let text = String::from_utf8(shown.stdout).unwrap();
    assert!(
        text.contains("Simulation") && text.contains("Average") && text.contains("10 of 10 tests")
    );
    println!(
        "Simulated average for ten bundled cases: {} / 10",
        report["average"]
    );
}

#[test]
fn worker_ceiling_and_peak_are_separate_from_review_order() {
    let run = Run::with_workers(false, 1048576, "8", Some("2"));
    let review = run.home.json(&["review", &run.plan], "", 0);
    assert_eq!(review["data"]["workers"], 2);
    let result = run.home.json(&run.args(), "", 0);
    let receipt = &result["data"]["receipt"];
    let max = receipt["capacity"].as_u64().unwrap();
    let peak = receipt["peak"].as_u64().unwrap();
    assert!(max <= 2 && peak >= 1 && peak <= max);
    let rows = result["data"]["results"][0]["cases"].as_array().unwrap();
    assert_eq!(rows.len(), 8);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["id"], review["data"]["cases"][i]["id"]);
        assert!(row["average"].is_string());
    }
}

#[test]
fn interrupt_checkpoints_completed_work_and_replay_never_restarts() {
    let run = Run::with_workers(true, 1048576, "10", Some("1"));
    let child = run
        .home
        .command()
        .args(run.args())
        .arg("--json")
        .spawn()
        .unwrap();
    let db = run.db();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        if db
            .query_row("SELECT count(*) FROM trial_grades", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
            > 0
        {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    use rustix::process::{Pid, Signal, kill_process};
    kill_process(Pid::from_raw(child.id() as i32).unwrap(), Signal::INT).unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(130),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["status"], "cancelled");
    assert!((1..20).contains(&run.count("trial_grades")));
    let count = run.count("stage_attempts");
    assert_eq!(
        run.count("stage_attempts WHERE state IN ('reserved','sent')"),
        0
    );
    assert_eq!(run.home.json(&run.args(), "", 130), value);
    assert_eq!(
        run.home.json(&["request", "stop", "request-42"], "", 0)["data"]["receipt"]["status"],
        "cancelled"
    );
    assert_eq!(count, run.count("stage_attempts"));
}

fn stopped_fixture() -> Run {
    let run = Run::with_workers(false, 1048576, "3", Some("1"));
    run.db().execute_batch("CREATE TRIGGER stop_first AFTER INSERT ON trial_grades BEGIN
           UPDATE requests SET status='cancelled',reason='Stopped by user.' WHERE status='active'; END;").unwrap();
    let original = run.home.json(&run.args(), "", 130);
    assert_eq!(run.count("trial_grades"), 1);
    assert_eq!(original, run.home.json(&run.args(), "", 130));
    run.db().execute_batch("DROP TRIGGER stop_first").unwrap();
    run
}

#[test]
fn reconciliation_is_read_only_for_execution_and_resume_needs_a_new_key() {
    let run = stopped_fixture();
    let plan = run.home.json(&["plan", "--reconcile", "1"], "", 0);
    let query = plan["ids"]["plan"].as_str().unwrap();
    let args = ["run", query, "--approve", query, "--request", "check"];
    let checked = run.home.json(&args, "", 0);
    assert_eq!(checked["data"]["dispatched"], false);
    assert_eq!(checked, run.home.json(&args, "", 0));
    assert_eq!(checked, run.home.json(&["request", "show", "check"], "", 0));
    let next = run.home.json(&["plan", "--continue", "1"], "", 0);
    let resume = next["ids"]["plan"].as_str().unwrap();
    let reviewed = run.home.json(&["review", resume], "", 0);
    assert_eq!(
        reviewed["data"]["progress"]["remaining"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let mut args = [
        "run",
        resume,
        "--approve",
        resume,
        "--grant",
        &run.grant,
        "--request",
        "request-42",
    ];
    run.home.json(&args, "", 2);
    assert_eq!(run.count("stage_attempts"), 1);
    args[7] = "resume";
    let result = run.home.json(&args, "", 0);
    assert_eq!(result["ids"]["runs"][0], next["ids"]["run"]);
    assert_eq!(result, run.home.json(&args, "", 0));
    assert_eq!(
        run.home.json(&run.args(), "", 130)["data"]["receipt"]["status"],
        "cancelled"
    );
    assert_eq!(run.count("trial_grades"), 3);
    assert_eq!(run.count("stage_attempts"), 3);
    assert_eq!(run.count("runs"), 1);
}

#[test]
fn close_preserves_grades_and_refuses_previously_prepared_continuation() {
    let run = stopped_fixture();
    let before = run.home.json(&["show", "1"], "", 0);
    let next = run.home.json(&["plan", "--continue", "1"], "", 0);
    let resume = next["ids"]["plan"].as_str().unwrap();
    {
        let db = mdbench::store::Store::open(&run.home.0.join("history")).unwrap();
        let id = db.resolve_run("1").unwrap();
        let stale = mdbench::identity::Digest::document(b"different request");
        assert!(db.close_reviewed(id, Some(stale)).is_err());
        assert_ne!(db.recovery(id).unwrap().status, "closed");
    }
    let closed = run.home.json(&["close", "1"], "", 0);
    assert_eq!(closed["data"]["progress"]["status"], "closed");
    run.home.json(&["plan", "--continue", "1"], "", 2);
    run.home.json(
        &[
            "run",
            resume,
            "--approve",
            resume,
            "--grant",
            &run.grant,
            "--request",
            "resume",
        ],
        "",
        2,
    );
    let after = run.home.json(&["show", "1"], "", 0);
    assert_eq!(after["data"]["status"], "closed");
    assert_eq!(after["data"]["cases"], before["data"]["cases"]);
    assert_eq!(run.count("stage_attempts"), 1);
    assert_eq!(run.home.json(&run.args(), "", 130)["status"], "cancelled");
}

#[test]
fn repeating_finalized_work_links_the_new_run_and_changed_plans_bind_the_parent() {
    let run = Run::new(false, 1048576, "1");
    let first = run.home.json(&run.args(), "", 0);
    let mut args = run.args();
    args[7] = "intentional";
    let second = run.home.json(&args, "", 0);
    assert_ne!(first["ids"]["runs"], second["ids"]["runs"]);
    assert_eq!(
        second["data"]["results"][0]["run"]["parent"],
        first["ids"]["runs"][0]
    );
    let plan = run.home.json(
        &["plan", "--from", "1", "--skill", "-", "--tests", "2"],
        "changed",
        0,
    );
    assert_eq!(plan["data"]["review"]["parent"], first["ids"]["runs"][0]);
}

#[test]
fn compare_retains_parent_and_never_dispatches() {
    let r = Run::new(true, 1048576, "2");
    let first = r.home.json(&r.args(), "", 0);
    let mut again = r.args();
    again[7] = "request-43";
    let second = r.home.json(&again, "", 0);
    let a = second["ids"]["runs"][0].as_str().unwrap();
    let baseline = first["ids"]["runs"][1].as_str().unwrap();
    let chosen = r.home.json(&["compare", a, "--against", baseline], "", 0);
    assert_eq!(chosen["ids"]["baseline"], baseline);
    assert_eq!(chosen["data"]["delta"]["amount"], "0.0");
    let default = r.home.json(&["compare", a], "", 0);
    assert_eq!(default["ids"]["baseline"], first["ids"]["runs"][0]);
    assert_eq!(r.count("stage_attempts"), 8);
    assert_eq!(r.count("requests"), 2);
}

#[test]
fn planned_pair_freezes_twenty_handoffs_and_an_independent_launch_is_historical() {
    let r = Run::with_workers(true, 1048576, "10", Some("3"));
    let first = r.home.json(&r.args(), "", 0);
    let schedule = &first["data"]["schedule"];
    let slots = schedule["planned"].as_array().unwrap();
    let calls = schedule["dispatched"].as_array().unwrap();
    assert_eq!(slots.len(), 20);
    assert_eq!(calls.len(), 20);
    for (slot, id) in slots.iter().zip(calls) {
        assert_eq!(slot["trial"], *id);
    }
    let first_run = &first["ids"]["runs"][0];
    let mut leads = 0;
    for pair in slots.as_chunks::<2>().0 {
        assert_eq!(pair[0]["case"], pair[1]["case"]);
        assert_ne!(pair[0]["run"], pair[1]["run"]);
        leads += usize::from(&pair[0]["run"] == first_run);
    }
    assert_eq!(leads, 5);
    let within = r.home.json(&["compare", "1", "--against", "2"], "", 0);
    assert_eq!(within["data"]["collection"], "planned");
    assert_eq!(within["data"]["group"], schedule["group"]);
    assert_eq!(
        within["data"]["candidate"]["trials"],
        json!({"observed":10,"planned":10})
    );
    let mut other = r.args();
    other[7] = "another-batch";
    let second = r.home.json(&other, "", 0);
    assert_ne!(schedule["group"], second["data"]["schedule"]["group"]);
    let across = r.home.json(&["compare", "3", "--against", "2"], "", 0);
    assert_eq!(across["data"]["collection"], "historical");
    assert!(across["data"]["group"].is_null());
    assert_eq!(r.count("dispatch_log"), 40);
}

#[cfg(feature = "tui")]
#[test]
fn read_history_and_public_sources_in_a_real_terminal_without_another_launch() {
    let run = Run::new(false, 1048576, "2");
    run.home.json(&run.args(), "", 0);
    let before = run.count("stage_attempts");
    let status = std::process::Command::new("python3")
        .args(["tests/terminal.py", env!("CARGO_BIN_EXE_mdbench")])
        .arg(run.home.0.join("history"))
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(run.count("stage_attempts"), before);
}

#[test]
fn public_files_exclude_private_bodies_and_disclose_capture_failures() {
    for (limit, status) in [(1048576, 0), (400, 4)] {
        let r = Run::new(false, limit, "1");
        r.home.json(&r.args(), "", status);
        r.db().execute("DELETE FROM active_packs", []).unwrap();
        let raw = r.home.output(&["export", "1"], "");
        let d: Value = serde_json::from_slice(&raw.stdout).unwrap();
        assert_eq!(
            r.home
                .json(&["export", "1", "--grade-set", "original"], "", 0)["data"],
            d
        );
        assert_eq!(d["source"]["simulated"], true);
        assert_eq!(d["selection"]["selected"], 1);
        assert!(d["fingerprint"].is_string());
        let t = &d["cases"][0]["trials"][0];
        assert_eq!(t["attempts"][0]["answer"], "withheld");
        if limit == 400 {
            assert_eq!(t["failure"], "Verifier output limit exceeded");
            assert_eq!(t["attempts"][0]["verification"], "truncated");
            assert!(d["reported"][0]["observation"]["missing"].is_string());
        } else {
            assert_eq!(
                d["reported"][0]["observation"]["value"],
                json!({"numerator":9,"denominator":1})
            );
        }
        let md = r.home.output(&["export", "1", "--format", "markdown"], "");
        assert!(md.status.success());
        let md = String::from_utf8(md.stdout).unwrap();
        assert!(md.contains("Simulated") && md.contains("withheld"));
        for body in [md, d.to_string()] {
            for token in [
                "--- a/export.py",
                "hidden-marker",
                "private/",
                "\"explanations\"",
                "\"grade\"",
                "\"checks\"",
            ] {
                assert!(!body.contains(token), "{token}");
            }
        }
        assert_eq!(r.count("stage_attempts"), 1);
    }
}

#[test]
fn native_records_keep_separate_measures_without_manufacturing_trials() {
    use mdbench::{
        identity::{ActivityId, Digest},
        metrics::*,
        store::{Record, Run, Store},
    };
    let home = Home::new();
    let mut db = Store::open(&home.0.join("history")).unwrap();
    let observations = [
        ("latency", Observation::Value(Fraction::new(71, 2).unwrap())),
        ("accuracy", Observation::Missing("timeout".into())),
        ("reward", Observation::Missing("verifier error".into())),
    ];
    let metrics = observations
        .into_iter()
        .map(|(name, observation)| Measurement {
            measure: Measure {
                name: name.into(),
                unit: (name == "latency").then(|| "ms".into()),
                rule: None,
            },
            observation,
            sample_count: None,
            coverage: Coverage::new(1, 3),
        })
        .collect::<Vec<_>>();
    let run = Run {
        id: ActivityId::new().unwrap(),
        parent: None,
        started: 1,
        title: "![image](https://example.invalid/)".into(),
        version: "1".into(),
        suite: Digest::text("suite"),
        skill: None,
        settings: Digest::text("settings"),
        trials: 3,
        simulated: false,
    };
    db.save(&Record::new(run, metrics.clone())).unwrap();
    let data = &home.json(&["export", "1"], "", 0)["data"];
    assert_eq!(data["reported"], json!(metrics));
    let latency = &data["reported"][0];
    assert_eq!(latency["measure"]["unit"], "ms");
    assert_eq!(
        latency["observation"]["value"],
        json!({"numerator":71,"denominator":2})
    );
    assert_eq!(latency["coverage"], json!({"observed":1,"planned":3}));
    let shown = home.json(&["show", "1"], "", 0);
    assert_eq!(shown["data"]["report"]["document"], *data);
    assert_eq!(shown["data"]["comparable"], false);
    let comparison = home.json(&["compare", "1", "--against", "1"], "", 0);
    assert_eq!(comparison["data"]["differences"], json!([]));
    assert!(!comparison["data"]["reasons"].as_array().unwrap().is_empty());
    assert_eq!(data["cases"], json!([]));
    assert!(data["fingerprint"].is_null());
    let md = String::from_utf8(
        home.output(&["export", "1", "--format", "markdown"], "")
            .stdout,
    )
    .unwrap();
    assert!(md.contains("timeout") && md.contains("verifier error") && md.contains("71/2"));
    assert!(
        md.lines()
            .filter(|l| l.contains("!["))
            .all(|l| l.starts_with("    "))
    );
}

#[test]
fn complete_public_rows_reconcile_by_identity_but_conflicts_block_deltas() {
    let run = Run::new(false, 1048576, "2");
    run.home.json(&run.args(), "", 0);
    let mut doc = run.home.json(&["export", "1"], "", 0)["data"].clone();
    doc["cases"].as_array_mut().unwrap().reverse();
    let read = |d: &Value| mdbench::import::read(&d.to_string()).unwrap();
    let good = read(&doc);
    assert!(good.comparable(), "{:?}", good.reasons);
    for (ptr, v) in [
        ("/selection/total", json!(1)),
        ("/source/simulated", json!(false)),
        ("/cases/0/id", Value::Null),
        ("/fingerprint", Value::Null),
        ("/reported/0/observation/value/numerator", json!(100)),
    ] {
        let mut changed = doc.clone();
        *changed.pointer_mut(ptr).unwrap() = v;
        let bad = read(&changed);
        assert!(!bad.comparable(), "{ptr}");
        assert_eq!(bad.recomputed, good.recomputed);
    }
}

#[test]
fn subset_round_trips_through_read_only_history() {
    let h = Home::new();
    let file = h.0.join("outside.json");
    fs::write(&file, include_str!("fixtures/reports/subset.json")).unwrap();
    let saved = h.json(&["import", "outside.json"], "", 0);
    assert_eq!(saved["ids"]["number"], 1);
    let raw = h.output(&["export", "1"], "");
    let doc: Value = serde_json::from_slice(&raw.stdout).unwrap();
    assert_eq!(doc["selection"]["total"], 86);
    assert_eq!(doc["selection"]["selected"], 12);
    assert_eq!(doc["cases"][10]["trials"][0]["failure"], "timeout");
    assert_eq!(doc["cases"][11]["trials"][0]["failure"], "verifier error");
    assert_eq!(doc["reported"][1]["measure"]["unit"], "ms");
    assert_eq!(doc["source"]["simulated"], true);
    assert_eq!(doc["source"]["run"], "original-34");
    assert_eq!(doc["omissions"][0], "Answers withheld by source");
    fs::write(&file, &raw.stdout).unwrap();
    let second = h.json(&["import", "outside.json", "--format", "mdbench"], "", 0);
    assert_ne!(saved["ids"]["run"], second["ids"]["run"]);
    assert_eq!(second["data"], saved["data"]);
    let show = h.json(&["show", "2"], "", 0);
    assert_eq!(show["data"]["report"]["document"], doc);
    assert_eq!(show["data"]["replay"], false);
    assert_eq!(show["data"]["regrade"], false);
    assert_eq!(
        h.json(&["show", "2", "--case", "11"], "", 0)["data"]["trial"]["failure"],
        "timeout"
    );
    assert_eq!(
        h.json(&["compare", "2", "--against", "1"], "", 0)["data"]["differences"],
        json!([])
    );
    h.json(&["plan", "--from", "2", "--rerun"], "", 2);
    let list = h.json(&["list"], "", 0);
    for bad in [
        "{}",
        "{\"schema\":1,\"schema\":1}",
        r#"{"format":"https://example.invalid/"}"#,
    ] {
        fs::write(&file, bad).unwrap();
        h.json(&["import", "outside.json"], "", 2);
    }
    h.json(&["import", "https://example.invalid/file"], "", 2);
    assert_eq!(h.json(&["list"], "", 0), list);
    let db = rusqlite::Connection::open(h.0.join("history/history.db")).unwrap();
    let set = "1".repeat(64);
    for flag in ["--grade-set", "--against-grade-set"] {
        let rejected = h.json(&["compare", "2", "--against", "1", flag, &set], "", 2);
        assert_eq!(rejected["errors"][0]["code"], "grade_set");
    }
    db.execute("UPDATE report_snapshots SET body='{}' WHERE number=1", [])
        .unwrap();
    assert_eq!(
        h.json(&["list"], "", 0)["data"]["runs"][1]["unavailable"],
        true
    );
    for (a, b) in [("1", "2"), ("2", "1")] {
        let rejected = h.json(&["compare", a, "--against", b], "", 2);
        assert_eq!(rejected["errors"][0]["code"], "damaged");
    }
    assert_eq!(h.json(&["show", "2"], "", 0), show);
    for table in ["stage_attempts", "runs", "active_packs"] {
        let count: i64 = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}

#[test]
fn reordered_import_matches_a_local_result_and_conflicting_total_survives_reimport() {
    let r = Run::new(false, 1048576, "2");
    let file = r.home.0.join("copy.json");
    fs::write(&file, include_str!("fixtures/reports/subset.json")).unwrap();
    r.home.json(&["import", "copy.json"], "", 0);
    r.home.json(&r.args(), "", 0);
    let mut doc = r.home.json(&["export", "2"], "", 0)["data"].clone();
    doc["cases"].as_array_mut().unwrap().reverse();
    fs::write(&file, doc.to_string()).unwrap();
    r.home.json(&["import", "copy.json"], "", 0);
    let pair = r.home.json(&["compare", "3", "--against", "2"], "", 0);
    assert_eq!(pair["data"]["reasons"], json!([]));
    assert_eq!(pair["data"]["differences"].as_array().unwrap().len(), 3);
    assert_eq!(pair["data"]["differences"][0]["change"]["amount"], "0");
    doc["reported"][0]["observation"]["value"]["numerator"] = json!(317);
    fs::write(&file, doc.to_string()).unwrap();
    let conflict = r.home.json(&["import", "copy.json"], "", 0);
    assert_eq!(conflict["data"]["comparable"], false);
    fs::write(&file, r.home.output(&["export", "4"], "").stdout).unwrap();
    assert_eq!(
        r.home.json(&["import", "copy.json"], "", 0)["data"],
        conflict["data"]
    );
    assert_eq!(
        r.home.json(&["compare", "5", "--against", "2"], "", 0)["data"]["differences"],
        json!([])
    );
    assert_eq!(r.count("history"), 1);
    assert_eq!(r.count("stage_attempts"), 2);
}
