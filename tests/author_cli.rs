//! Exercise real headless commands, independent grants and the durable database.
mod support;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
};
use support::Home;

fn grant(home: &Home, plan: &str) -> String {
    let mut policy = home.json(&["grant", "template", plan], "", 0)["data"]["policy"].clone();
    policy["expires"] = json!(4102444800_i64);
    let dir = home.0.join("history/operator");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .unwrap();
    let file = dir.join("local.json");
    fs::write(&file, policy.to_string()).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let work = home.0.join("operator-work");
    fs::create_dir_all(&work).unwrap();
    let result = home
        .command()
        .current_dir(work)
        .args(["grant", "apply", "--file", file.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice::<Value>(&result.stdout).unwrap()["ids"]["grant"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn run(home: &Home, p: &Value, key: &str, expected: i32) -> Value {
    let id = p["ids"]["plan"].as_str().unwrap();
    home.json(&["review", id], "", 0);
    let g = grant(home, id);
    let args = ["run", id, "--approve", id, "--grant", &g, "--request", key];
    let outcome = home.json(&args, "", expected);
    let duplicate = home.json(&args, "", expected);
    assert_eq!(duplicate["ids"], outcome["ids"]);
    let record = home.json(&["request", "show", key], "", 0);
    assert_eq!(record["ids"]["request"], outcome["ids"]["request"]);
    outcome
}

fn edit(home: &Home, id: &str, position: usize, clear: bool) {
    let draft = home.json(&["draft", "show", id], "", 0);
    let mut item = draft["data"]["cases"][position - 1]["item"].clone();
    item.as_object_mut().unwrap().remove("expected_present");
    if clear {
        item["checks"] = json!([])
    } else {
        item["assignment"] = json!("Reconsider duplicates under a different rule.")
    }
    fs::write(home.0.join("edit.json"), item.to_string()).unwrap();
    home.json(
        &[
            "draft",
            "edit",
            id,
            "--at-revision",
            &draft["data"]["revision"].to_string(),
            "--case",
            &position.to_string(),
            "--file",
            "edit.json",
        ],
        "",
        0,
    );
}

#[test]
fn create_validate_and_freeze_are_separately_approved() {
    let home = Home::new();
    let p1 = home.json(
        &["plan", "--skill", "-", "--generate", "--tests", "10"],
        "hidden-marker",
        0,
    );
    assert_eq!(p1["data"]["count"], 10);
    let id = p1["ids"]["plan"].as_str().unwrap();
    home.json(&["run", id, "--request", "bad"], "", 2);
    let q = run(&home, &p1, "create", 0);
    let draft = q["ids"]["draft"].as_str().unwrap();
    assert_eq!(q["ids"]["runs"], json!([]));
    assert_eq!(
        home.json(&["draft", "list"], "", 0)["data"]["drafts"],
        json!([draft])
    );
    let p1_grant = grant(&home, id);
    home.json(
        &[
            "run",
            id,
            "--approve",
            id,
            "--grant",
            &p1_grant,
            "--request",
            "duplicate-creation",
        ],
        "",
        2,
    );
    home.json(&["plan", "--draft", draft], "", 2);
    let p2 = home.json(&["plan", "--validate", draft], "", 0);
    assert_eq!(p2["data"]["validation"]["controls"], 50);
    assert_eq!(p2["data"]["validation"]["executions"], 0);
    run(&home, &p2, "validate", 0);
    let p3 = home.json(
        &["plan", "--draft", draft, "--compare-without-skill"],
        "",
        0,
    );
    let plan = p3["ids"]["plan"].as_str().unwrap();
    let stale = grant(&home, plan);
    let db = || mdbench::store::Store::open(&home.0.join("history")).unwrap();
    assert!(db().history().unwrap().is_empty());
    let outcome = run(&home, &p3, "pair", 0);
    assert_eq!(outcome["ids"]["runs"].as_array().unwrap().len(), 2);
    assert_eq!(db().history().unwrap().len(), 2);
    let parent = outcome["ids"]["runs"][0].as_str().unwrap();
    edit(&home, draft, 2, false);
    home.json(
        &[
            "run",
            plan,
            "--approve",
            plan,
            "--grant",
            &stale,
            "--request",
            "after-edit",
        ],
        "",
        2,
    );
    assert_eq!(db().history().unwrap().len(), 2);
    let replay = home.json(&["plan", "--from", parent, "--rerun"], "", 0);
    assert_eq!(replay["ids"]["suite"], p3["ids"]["suite"]);
    run(&home, &replay, "replay", 0);
    assert_eq!(db().history().unwrap().len(), 3);
}

#[test]
fn extend_repair_and_propose_preserve_untouched_receipts() {
    let home = Home::new();
    let p1 = home.json(&["plan", "--generate", "--skill", "-"], "hidden-marker", 0);
    assert_eq!(p1["data"]["count"], 10);
    let q = run(&home, &p1, "initial", 0);
    let d = q["ids"]["draft"].as_str().unwrap();
    let check = || home.json(&["plan", "--validate", d], "", 0);
    let show = || home.json(&["draft", "show", d], "", 0)["data"].clone();
    run(&home, &check(), "first", 0);
    let before = show();
    let more = home.json(&["plan", "--extend", d, "--tests", "13"], "", 0);
    assert_eq!(more["data"]["count"], 3);
    assert_eq!(more["data"]["instructions"], p1["data"]["instructions"]);
    run(&home, &more, "extend", 0);
    assert_eq!(check()["data"]["count"], 3);
    let waiting = home.json(&["plan", "--continue-draft", d], "", 0);
    run(&home, &waiting, "extension", 0);
    assert_eq!(show()["count"], 13);
    edit(&home, d, 11, false);
    let p = check();
    assert_eq!(p["data"]["count"], 1);
    run(&home, &p, "mismatch", 3);
    assert_eq!(show()["cases"][10]["state"], "Needs validation");
    let repair = home.json(&["plan", "--repair", d, "--case", "11"], "", 0);
    assert_eq!(repair["data"]["instructions"], p1["data"]["instructions"]);
    run(&home, &repair, "repair", 0);
    run(&home, &check(), "recheck", 0);
    edit(&home, d, 13, true);
    home.json(&["plan", "--draft", d], "", 2);
    for (action, key) in [("decline-checks", "offer"), ("accept-checks", "restore")] {
        let proposal = home.json(&["plan", "--propose-checks", d, "--case", "13"], "", 0);
        run(&home, &proposal, key, 0);
        let row = show();
        assert_eq!(row["cases"][12]["state"], "Review checks");
        home.json(
            &[
                "draft",
                action,
                d,
                "--at-revision",
                &row["revision"].to_string(),
                "--case",
                "13",
            ],
            "",
            0,
        );
        home.json(&["plan", "--draft", d], "", 2);
    }
    run(&home, &check(), "accepted", 0);
    let done = show();
    assert_eq!(
        &done["cases"].as_array().unwrap()[..10],
        before["cases"].as_array().unwrap()
    );
    let eval = home.json(&["plan", "--draft", d], "", 0);
    let result = run(&home, &eval, "thirteen", 0);
    assert_eq!(result["ids"]["runs"].as_array().unwrap().len(), 1);
    home.json(
        &["plan", "--skill", "-", "--generate", "--tests", "14"],
        "hidden-marker",
        2,
    );
    assert!(
        !home
            .json(&["pack", "list"], "", 0)
            .to_string()
            .contains("cli-authoring")
    );
}

#[test]
fn a_concurrent_edit_either_prevents_admission_or_leaves_the_frozen_run_intact() {
    use mdbench::{run::Launch, store::Store};
    let home = Home::new();
    let create = home.json(
        &["plan", "--skill", "-", "--generate", "--tests", "1"],
        "hidden-marker",
        0,
    );
    let q = run(&home, &create, "create-one", 0);
    let id = q["ids"]["draft"].as_str().unwrap();
    let check = home.json(&["plan", "--validate", id], "", 0);
    run(&home, &check, "check-one", 0);
    let preview = home.json(&["plan", "--draft", id], "", 0);
    let p = preview["ids"]["plan"].as_str().unwrap();
    let g = grant(&home, p).parse().unwrap();
    let plan = p.parse().unwrap();
    let mut runner = Store::open(&home.0.join("history")).unwrap();
    let editor = Store::open(&home.0.join("history")).unwrap();
    let draft = editor.author_draft(id.parse().unwrap()).unwrap();
    let mut item = draft.slots[0].item.clone().unwrap();
    item.checks.clear();
    let start = std::sync::Barrier::new(2);
    let outcome = std::thread::scope(|scope| {
        let barrier = &start;
        let worker = scope.spawn(move || {
            barrier.wait();
            runner.launch(&Launch {
                plan,
                approval: plan,
                grant: g,
                key: "race",
            })
        });
        start.wait();
        editor
            .edit_author_slot(draft.id, draft.revision, 1, &item)
            .unwrap();
        worker.join().unwrap()
    });
    let history = editor.history().unwrap();
    match outcome {
        Ok(receipt) => {
            assert_eq!(receipt.status, "complete");
            assert_eq!(history.len(), 1);
            let frozen = editor.inspect(receipt.runs[0], None).unwrap();
            assert_eq!(frozen.run.suite.to_string(), preview["ids"]["suite"]);
            assert!(frozen.draft.rows()[0].custom.is_none());
        }
        Err(e) => {
            assert_eq!(e.code, "stale");
            assert!(history.is_empty());
            assert!(editor.lookup("race").is_err());
        }
    }
    assert!(
        editor.author_draft(draft.id).unwrap().slots[0]
            .validation
            .is_none()
    );
    home.json(&["plan", "--draft", id], "", 2);
}

#[test]
fn pilot_is_explicit_and_findings_follow_the_saved_skill() {
    let h = Home::new();
    let base = h.json(
        &["plan", "--skill", "-", "--tests", "1"],
        "first instruction",
        0,
    );
    run(&h, &base, "before-pilot", 0);
    assert_eq!(
        h.json(&["pilot", "show", "1"], "", 0)["data"]["status"],
        "unmeasured"
    );
    h.json(&["plan", "--from", "1", "--pilot"], "", 2);
    h.json(
        &["plan", "--from", "1", "--pilot", "--target", "success-1"],
        "",
        2,
    );
    let p = h.json(
        &["plan", "--from", "1", "--pilot", "--target", "score-8"],
        "",
        0,
    );
    assert_eq!(p["data"]["review"]["pilot"]["independent"], false);
    let receipt = run(&h, &p, "run-pilot", 0);
    assert_eq!(
        receipt["data"]["schedule"]["planned"]
            .as_array()
            .unwrap()
            .len(),
        10
    );
    let findings = h.json(&["pilot", "show", "1"], "", 0);
    assert_eq!(findings["data"]["status"], "inconclusive");
    let trial = &findings["data"]["matching"][0]["cases"][0];
    assert_eq!(trial["with_skill"]["observed"], 5);
    assert_eq!(trial["without_skill"]["observed"], 5);
    assert!(trial["flag"].is_null() && trial["with_skill"]["wilson_95"].is_null());
    for n in ["2", "3"] {
        assert_eq!(
            h.json(&["pilot", "show", n], "", 0)["data"]["matching"],
            findings["data"]["matching"]
        );
    }
    let next = h.json(
        &["plan", "--from", "1", "--new-version", "-"],
        "second instruction",
        0,
    );
    run(&h, &next, "changed", 0);
    let now = h.json(&["pilot", "show", "4"], "", 0);
    assert_eq!(now["data"]["status"], "unmeasured");
    assert_eq!(now["data"]["other_runs"].as_array().unwrap().len(), 1);
    assert_eq!(h.json(&["pilot", "show", "1"], "", 0), findings);
}
