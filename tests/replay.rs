mod support;
use mdbench::{pack::registry::Action, store::Store};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
};
use support::Home;

const FILE: &str = "---\nname: original\n---\nPreserve hidden-marker.\n";

fn file_plan(h: &Home, args: &[&str]) -> Value {
    let output = h
        .command()
        .current_dir(h.0.join("skills"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("hidden-marker"));
    serde_json::from_slice(&output.stdout).unwrap()
}

fn fixture() -> (Home, Value) {
    let h = Home::new();
    fs::create_dir(h.0.join("skills")).unwrap();
    fs::write(h.0.join("skills/SKILL.md"), FILE).unwrap();
    let p = file_plan(
        &h,
        &[
            "plan",
            "--skill",
            "SKILL.md",
            "--tests",
            "2",
            "--workers",
            "1",
        ],
    );
    fs::DirBuilder::new()
        .mode(0o700)
        .create(h.0.join("history/operator"))
        .unwrap();
    fs::create_dir(h.0.join("work")).unwrap();
    (h, p)
}

fn grant(h: &Home, plan: &Value) -> Value {
    let id = plan["ids"]["plan"].as_str().unwrap();
    let mut policy = h.json(&["grant", "template", id], "", 0)["data"]["policy"].clone();
    policy["expires"] = json!(4102444800_i64);
    let file = h.0.join("history/operator/replay.json");
    fs::write(&file, policy.to_string()).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let output = h
        .command()
        .current_dir(h.0.join("work"))
        .args(["grant", "apply", "--file", file.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn launch(h: &Home, plan: &Value, key: &str) -> Value {
    let id = plan["ids"]["plan"].as_str().unwrap();
    let grant = grant(h, plan);
    h.json(
        &[
            "run",
            id,
            "--grant",
            grant["ids"]["grant"].as_str().unwrap(),
            "--approve",
            id,
            "--request",
            key,
        ],
        "",
        0,
    )["data"]["results"][0]
        .clone()
}

#[test]
fn skill_identity_uses_reviewed_bytes_even_after_a_move_edit_or_removal() {
    let (h, p) = fixture();
    let original = launch(&h, &p, "first");
    let root = original["run"]["id"].as_str().unwrap();
    assert_eq!(original["provenance"]["skill_available"], true);
    assert_eq!(original["provenance"]["observed_use"], "unknown");
    assert_eq!(
        original["provenance"]["app_version"],
        env!("CARGO_PKG_VERSION")
    );
    fs::rename(h.0.join("skills/SKILL.md"), h.0.join("skills/moved.md")).unwrap();
    let changed = ["plan", "--from", root, "--new-version", "moved.md"];
    let moved = file_plan(&h, &changed);
    fs::write(
        h.0.join("skills/moved.md"),
        format!("{FILE}Test invalid values."),
    )
    .unwrap();
    let edited = file_plan(&h, &changed);
    fs::remove_file(h.0.join("skills/moved.md")).unwrap();
    let draft = p["ids"]["draft"].as_str().unwrap();
    h.json(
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
    let rerun = h.json(&["plan", "--from", "1", "--rerun"], "", 0);
    let without = h.json(&["plan", "--from", "1", "--without-skill"], "", 0);
    for item in [&rerun, &moved, &edited, &without] {
        assert_eq!(item["ids"]["suite"], p["ids"]["suite"]);
        assert_eq!(
            item["data"]["review"]["settings"],
            p["data"]["review"]["settings"]
        );
        assert_eq!(item["data"]["workers"], 1);
    }
    for (plan, key) in [
        (&rerun, "rerun"),
        (&moved, "moved"),
        (&edited, "new"),
        (&without, "absent"),
    ] {
        let next = launch(&h, plan, key);
        assert_ne!(next["run"]["id"], root);
        assert_eq!(next["run"]["parent"], root);
        assert_eq!(next["run"]["trials"], 2);
        match key {
            "absent" => {
                assert!(next["run"]["skill"].is_null());
                assert_eq!(next["provenance"]["observed_use"], "not_applicable");
                assert_eq!(plan["data"]["inputs"], json!([]));
            }
            "new" => assert_ne!(next["run"]["skill"], original["run"]["skill"]),
            _ => assert_eq!(next["run"]["skill"], original["run"]["skill"]),
        }
    }
    let comparison = h.json(&["compare", "4"], "", 0);
    assert_eq!(comparison["ids"]["baseline"], root);
    assert!(comparison["data"]["reasons"].as_array().unwrap().is_empty());
}

#[test]
fn paste_requires_name_acknowledgment_and_quarantine_preserves_prior_results() {
    let (h, p) = fixture();
    let first = launch(&h, &p, "first");
    let text = "---\r\nname: 'replacement'\r\n---\r\nReview errors.\r\n";
    let args = &["plan", "--from", "1", "--new-version", "-"][..];
    assert_eq!(h.json(args, text, 2)["errors"][0]["code"], "name_changed");
    h.json(&[args, &["--accept-name-change"]].concat(), text, 0);
    let mut db = Store::open(&h.0.join("history")).unwrap();
    let draft = db
        .draft(p["ids"]["draft"].as_str().unwrap().parse().unwrap(), None)
        .unwrap();
    let pin = draft.rows()[0].origin.unwrap();
    let replay = ["plan", "--from", "1", "--rerun"];
    let approved = h.json(&replay, "", 0);
    let id = approved["ids"]["plan"].as_str().unwrap();
    let g = grant(&h, &approved);
    db.notify_case(pin, Action::Retire, "New revision available")
        .unwrap();
    let stopped = h.json(
        &[
            "run",
            id,
            "--grant",
            g["ids"]["grant"].as_str().unwrap(),
            "--approve",
            id,
            "--request",
            "retired",
        ],
        "",
        2,
    );
    assert_eq!(stopped["errors"][0]["code"], "stale");
    let output = h.output(&["plan", "--from", "1", "--rerun", "--json"], "");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("retired"));
    let retired: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(retired["warnings"].as_array().unwrap().len(), 1);
    db.notify_case(pin, Action::Quarantine, "Expected answer disclosed")
        .unwrap();
    assert_eq!(h.json(&replay, "", 2)["errors"][0]["code"], "quarantined");
    let saved = h.json(&["show", "1"], "", 0);
    assert_eq!(saved["data"]["average"], first["average"]);
    assert!(
        saved["data"]["notices"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["action"] == "quarantined" && n["replacements"].is_array())
    );
}

#[test]
fn derived_judging_grant_preserves_the_original_input_boundary() {
    let (h, _) = fixture();
    let p = file_plan(
        &h,
        &[
            "plan",
            "--skill",
            ".",
            "--pack",
            "cli-judged",
            "--tests",
            "1",
        ],
    );
    launch(&h, &p, "judged");
    let mut settings = p["data"]["review"]["settings"].clone();
    for k in ["judge", "projection"] {
        settings[k]["model"] = json!("simulation-judge-v2");
    }
    fs::write(h.0.join("grading.json"), settings.to_string()).unwrap();
    let review = h.json(
        &["plan", "--regrade", "1", "--settings", "grading.json"],
        "",
        0,
    );
    let plan = review["ids"]["plan"].as_str().unwrap();
    let policy = h.json(&["grant", "template", plan], "", 0);
    assert_eq!(
        policy["data"]["policy"]["input_roots"],
        json!([p["data"]["review"]["input_root"]])
    );
}

#[test]
fn failed_upgrade_keeps_old_scores_readable() {
    let (h, p) = fixture();
    let first = launch(&h, &p, "first");
    let db = rusqlite::Connection::open(h.0.join("history/history.db")).unwrap();
    let current: i64 = db
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    db.execute_batch("DROP TABLE run_provenance; PRAGMA user_version=19;")
        .unwrap();
    drop(db);
    fs::write(h.0.join(format!("history/failed-v19-to-v{current}")), []).unwrap();
    let out = h.json(&["show", "1"], "", 0);
    assert!(out["data"]["provenance"]["app_version"].is_null());
    assert_eq!(out["data"]["average"], first["average"]);
    let compared = h.json(&["compare", "1", "--against", "1"], "", 0);
    assert_eq!(compared["data"]["candidate"]["average"], first["average"]);
}

#[test]
fn three_conditions_use_distinct_reviewed_bytes_on_one_frozen_suite() {
    let (h, _) = fixture();
    let other = h.0.join("skills/second.md");
    fs::write(&other, "---\nname: second\n---\nCheck all inputs").unwrap();
    let p = file_plan(
        &h,
        &[
            "plan",
            "--skill",
            "SKILL.md",
            "--also-skill",
            "second.md",
            "--compare-without-skill",
            "--tests",
            "1",
            "--pack",
            "cli-judged",
        ],
    );
    assert_eq!(p["data"]["review"]["candidate"]["slots"], 3);
    assert_eq!(p["data"]["review"]["estimate"]["judge_attempts"], 3);
    fs::remove_file(other).unwrap();
    launch(&h, &p, "three");
    let group = h.json(&["request", "show", "three"], "", 0);
    let runs = group["data"]["results"].as_array().unwrap();
    assert_eq!(runs.len(), 3);
    assert_ne!(runs[0]["run"]["skill"], runs[1]["run"]["skill"]);
    assert!(runs[2]["run"]["skill"].is_null());
    for row in runs {
        assert_eq!(row["run"]["suite"], p["ids"]["suite"]);
        assert_eq!(
            row["provenance"]["skill_available"],
            row["run"]["skill"].is_string()
        );
    }
    let db = rusqlite::Connection::open(h.0.join("history/history.db")).unwrap();
    let count = |sql: &str| db.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!(
        count("SELECT COUNT(DISTINCT input_digest) FROM trial_outputs"),
        3
    );
    assert_eq!(count("SELECT COUNT(*) FROM judge_projections"), 3);
    assert_eq!(
        count("SELECT COUNT(DISTINCT digest) FROM judge_projections"),
        1
    );
    let rerun = h.json(&["plan", "--from", "2", "--rerun"], "", 0);
    assert_eq!(
        rerun["data"]["review"]["candidate"]["conditions"][0]["skill"],
        runs[1]["run"]["skill"]
    );
    assert_eq!(rerun["data"]["inputs"].as_array().unwrap().len(), 1);
    let paired = h.json(&["plan", "--from", "2", "--compare-without-skill"], "", 0);
    assert_eq!(paired["data"]["review"]["candidate"]["slots"], 2);
    assert_eq!(paired["ids"]["suite"], p["ids"]["suite"]);
    h.json(&["plan", "--from", "3", "--compare-without-skill"], "", 2);
}
