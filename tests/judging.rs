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
