mod support;
use mdbench::{policy::Scope, store::Store};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use support::Home;

fn local(home: &Home) -> Value {
    let base = Path::new("packs/cli-maintenance");
    let mut m: Value =
        serde_json::from_str(&fs::read_to_string(base.join("pack.json")).unwrap()).unwrap();
    let dest = home.0.join("local");
    for asset in m["assets"].as_array().unwrap() {
        let name = asset["path"].as_str().unwrap();
        fs::create_dir_all(dest.join(name).parent().unwrap()).unwrap();
        fs::copy(base.join(name), dest.join(name)).unwrap();
    }
    m["source"] = json!("a/local");
    fs::write(dest.join("pack.json"), m.to_string()).unwrap();
    m
}
fn edit(home: &Home) {
    let content =
        json!({"assignment":"Add a parser","setup":"Two formats","checks":[],"improvements":[]});
    fs::write(home.0.join("edit.json"), content.to_string()).unwrap();
}
fn notice(home: &Home, id: &Value) -> String {
    let path = home.0.join("notice.json");
    fs::write(
        &path,
        json!({"case":id,"reason":"Ambiguous example"}).to_string(),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn registry_updates_and_removal_preserve_draft_and_review() {
    let home = Home::new();
    let mut m = local(&home);
    let old = home.json(&["pack", "add", "local"], "", 0);
    home.json(&["pack", "add", "local"], "", 2);
    let plan = home.json(&["plan", "--skill", "-", "--tests", "2"], "text", 0);
    assert_eq!(
        plan["data"]["review"]["candidate"]["source"]["revision"],
        old["ids"]["pack"]
    );
    m["cases"][0]["title"] = json!("New task title");
    fs::write(home.0.join("local/pack.json"), m.to_string()).unwrap();
    let update = home.json(&["pack", "update", "local"], "", 0);
    assert_ne!(update["ids"], old["ids"]);
    home.json(&["pack", "remove", "a/local"], "", 0);
    assert_eq!(
        home.json(&["pack", "list"], "", 0)["data"]["packs"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    home.json(&["pack", "update", "local"], "", 2);
    let id = plan["ids"]["plan"].as_str().unwrap();
    assert_eq!(home.json(&["review", id], "", 0), plan);
}

#[test]
fn operator_notices_exclude_cases_from_auto_and_existing_catalogs() {
    let home = Home::new();
    let operator = Home::new();
    local(&home);
    let pack = home.json(&["pack", "add", "local"], "", 0);
    let cases = &pack["data"]["cases"];
    let plan = home.json(&["plan", "--skill", "-", "--tests", "1"], "some text", 0);
    let draft = plan["ids"]["draft"].as_str().unwrap();
    let file = notice(&home, &cases[1]["revision"]);
    home.json(&["pack", "quarantine", "--file", &file], "", 2);
    let file = notice(&operator, &cases[1]["revision"]);
    let args = ["pack", "quarantine", "--file", &file];
    let ci = home
        .command()
        .args(args)
        .env("CI", "true")
        .output()
        .unwrap();
    assert_eq!(ci.status.code(), Some(2));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
    home.json(&args, "", 2);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    home.json(&args, "", 0);
    let replaced = cases[1]["id"].as_str().unwrap();
    home.json(
        &[
            "draft",
            "edit",
            draft,
            "--at-revision",
            "1",
            "--case",
            "01",
            "--replace",
            replaced,
        ],
        "",
        2,
    );
    let larger = home.json(
        &["draft", "edit", draft, "--at-revision", "1", "--tests", "2"],
        "",
        0,
    );
    assert_ne!(larger["data"]["cases"][1]["id"], replaced);
    let file = notice(&operator, &cases[0]["revision"]);
    home.json(&["pack", "retire", "--file", &file], "", 0);
    let saved = home.json(&["draft", "show", draft], "", 0);
    assert_eq!(saved["data"]["notices"][0]["reason"], "Ambiguous example");
    let auto = home.json(&["plan", "--skill", "-", "--tests", "2"], "text", 0);
    for c in auto["data"]["cases"].as_array().unwrap() {
        assert!(c["id"] != cases[0]["id"] && c["id"] != cases[1]["id"]);
    }
}

#[test]
fn one_concurrent_edit_wins_and_prior_plan_remains_readable() {
    let home = Home::new();
    edit(&home);
    let plan = home.json(&["plan", "--skill", "-", "--tests", "3"], "text", 0);
    let draft = plan["ids"]["draft"].as_str().unwrap();
    let id = plan["ids"]["plan"].as_str().unwrap();
    let args = [
        "draft",
        "edit",
        draft,
        "--at-revision",
        "1",
        "--case",
        "02",
        "--file",
        "edit.json",
        "--json",
    ];
    let a = home.command().args(args).spawn().unwrap();
    let b = home.command().args(args).spawn().unwrap();
    let mut codes = [a, b].map(|child| child.wait_with_output().unwrap().status.code().unwrap());
    codes.sort();
    assert_eq!(codes, [0, 2]);
    let new = home.json(&["draft", "show", draft], "", 0);
    let old = home.json(&["draft", "show", draft, "--at-revision", "1"], "", 0);
    assert_eq!(new["data"]["revision"], 2);
    assert_eq!(new["data"]["label"], "modified");
    for index in [0, 2] {
        assert_eq!(new["data"]["cases"][index], old["data"]["cases"][index]);
    }
    let prior = home.json(&["review", id], "", 0);
    assert_eq!(prior["data"]["stale"], true);
    assert_eq!(prior["data"]["review"], plan["data"]["review"]);
    let db = Store::open(&home.0.join("history")).unwrap();
    let pin = id.parse().unwrap();
    assert!(
        db.check_review(
            pin,
            pin,
            &Scope {
                plan: pin,
                expires_at: 10,
                revoked: false,
                ceiling: 0
            },
            1
        )
        .is_err()
    );
    let unsafe_edit = r#"{"assignment":"api\u005fkey=synthetic-token","setup":"text","checks":[],"improvements":[]}"#;
    fs::write(home.0.join("edit.json"), unsafe_edit).unwrap();
    home.json(
        &[
            "draft",
            "edit",
            draft,
            "--at-revision",
            "2",
            "--case",
            "01",
            "--file",
            "edit.json",
        ],
        "",
        2,
    );
    assert_eq!(home.json(&["draft", "show", draft], "", 0), new);
    for f in fs::read_dir(home.0.join("history")).unwrap() {
        let bytes = fs::read(f.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("synthetic-token"));
    }
}

#[test]
fn invalid_json_position_cannot_rebind_a_mutation_and_references_stay_private() {
    let home = Home::new();
    local(&home);
    home.json(&["pack", "add", "local"], "", 0);
    let bad = home.output(&["pack", "remove", "--json", "a/local"], "");
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(
        serde_json::from_slice::<Value>(&bad.stdout).unwrap()["errors"][0]["code"],
        "arguments"
    );
    assert_eq!(
        home.json(&["pack", "list"], "", 0)["data"]["packs"][0]["source"],
        "a/local"
    );
    let plan = home.json(&["plan", "--skill", "-", "--tests", "2"], "input", 0);
    let draft = plan["ids"]["draft"].as_str().unwrap();
    fs::write(
        home.0.join("change.json"),
        json!({"assignment":"custom task","setup":"source","expected":"hidden-marker"}).to_string(),
    )
    .unwrap();
    let edited = home.json(
        &[
            "draft",
            "edit",
            draft,
            "--at-revision",
            "1",
            "--case",
            "02",
            "--file",
            "change.json",
        ],
        "",
        0,
    );
    assert_eq!(
        edited["data"]["cases"][1]["custom"]["expected_present"],
        true
    );
    assert_eq!(edited, home.json(&["draft", "show", draft], "", 0));
    let stored = Store::open(&home.0.join("history"))
        .unwrap()
        .draft(draft.parse().unwrap(), None)
        .unwrap();
    assert_eq!(
        stored.rows()[1]
            .custom
            .as_ref()
            .unwrap()
            .expected
            .as_deref(),
        Some("hidden-marker")
    );
}

#[test]
fn a_symlink_input_root_cannot_reclassify_a_notice() {
    let home = Home::new();
    let operator = Home::new();
    local(&home);
    let pack = home.json(&["pack", "add", "local"], "", 0);
    let file = notice(&operator, &pack["data"]["cases"][0]["revision"]);
    let link = home.0.join("input-link");
    std::os::unix::fs::symlink(&operator.0, &link).unwrap();
    let denied = home
        .command()
        .env("MDBENCH_INPUT_ROOT", link)
        .args(["pack", "quarantine", "--file", &file])
        .output()
        .unwrap();
    assert_eq!(denied.status.code(), Some(2));
}

#[test]
fn case_aliases_cannot_promote_a_notice_from_an_input_tree() {
    let home = Home::new();
    let inputs = Home::new();
    local(&home);
    let pack = home.json(&["pack", "add", "local"], "", 0);
    let file = notice(&inputs, &pack["data"]["cases"][1]["revision"]);
    let alias = inputs
        .0
        .with_file_name(inputs.0.file_name().unwrap().to_ascii_uppercase());
    if !alias.is_dir() {
        return;
    } // case-sensitive filesystem
    let result = home
        .command()
        .env("MDBENCH_INPUT_ROOT", alias)
        .args(["pack", "retire", "--file", &file, "--json"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    let result: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(result["errors"].to_string().contains("operator"));
}
