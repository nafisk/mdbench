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
fn ten_distinct_results_produce_an_average_and_full_coverage() {
    let run = Run::new(false, 1048576, "10");
    let response = run.home.json(&run.args(), "", 0);
    let report = &response["data"]["results"][0];
    assert_eq!(report["tests"], json!({"observed":10,"planned":10}));
    assert_eq!(report["trials"], json!({"observed":10,"planned":10}));
    let cases = report["cases"].as_array().unwrap();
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
