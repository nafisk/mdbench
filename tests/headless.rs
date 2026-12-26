mod support;
use mdbench::{
    policy::Settings,
    report::{Report, Status},
    store::Store,
};
use serde_json::json;
use std::{fs, io, os::unix::fs::symlink};
use support::Home;

#[test]
fn saved_plan_reopens_the_exact_masked_inputs_without_dispatch() {
    let home = Home::new();
    fs::create_dir(home.0.join("pony")).unwrap();
    let file = home.0.join("pony/SKILL.md");
    fs::write(&file, "hidden-marker").unwrap();
    let plan = home.json(
        &["plan", "--skill", "./pony", "--pack", "cli-maintenance"],
        "",
        0,
    );
    assert_eq!(plan["status"], "complete");
    assert_eq!(plan["data"]["cases"].as_array().unwrap().len(), 10);
    assert_eq!(
        plan["data"]["cases"][0]["checks"].as_array().unwrap().len(),
        6
    );
    assert!(plan["data"]["cases"][0]["assignment"].is_string());
    assert_eq!(plan["data"]["inputs"][0]["bytes"], 13);
    assert_eq!(
        plan["data"]["review"]["estimate"],
        json!({"execution_attempts":10,"judge_attempts":0,"budget":0})
    );
    let id = plan["ids"]["plan"].as_str().unwrap();
    fs::write(&file, "new contents").unwrap();
    assert_eq!(home.json(&["review", id], "", 0), plan);
    let text = home.output(&["review", id], "");
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains("01  ") && text.contains("Improvement") && text.contains("Inputs"));
    assert!(!text.contains("private/") && !text.contains("hidden-marker"));
    assert!(
        Store::open(&home.0.join("history"))
            .unwrap()
            .history()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn piped_skill_and_no_skill_have_explicit_conditions() {
    let home = Home::new();
    let mut settings = Settings::default();
    settings.execution.retries = 1;
    settings.execution.model = "supplied\r\u{202e}warning".into();
    fs::write(
        home.0.join("limits.json"),
        serde_json::to_vec(&settings).unwrap(),
    )
    .unwrap();
    let plan = home.json(
        &[
            "plan",
            "--skill",
            "-",
            "--tests",
            "3",
            "--compare-without-skill",
            "--trials",
            "2",
            "--settings",
            "limits.json",
        ],
        "hidden-marker\nline 2",
        0,
    );
    let review = &plan["data"]["review"];
    assert_eq!(review["candidate"]["slots"], 12);
    assert_eq!(review["estimate"]["execution_attempts"], 24);
    assert_eq!(review["estimate"]["judge_attempts"], 0);
    let output = home.output(&["review", plan["ids"]["plan"].as_str().unwrap()], "");
    assert!(
        !String::from_utf8(output.stdout)
            .unwrap()
            .contains(['\r', '\u{202e}'])
    );
    let base = home.json(
        &[
            "plan",
            "--without-skill",
            "--pack",
            "cli-maintenance",
            "--tests",
            "3",
        ],
        "",
        0,
    );
    assert_eq!(
        base["data"]["review"]["candidate"]["conditions"],
        json!(["without_skill"])
    );
    assert_eq!(base["data"]["inputs"], json!([]));
    assert_eq!(base["data"]["dispatched"], false);
}

#[test]
fn literal_paths_and_invalid_input_never_invoke_a_shell_or_leak() {
    let home = Home::new();
    let path = "skill $(touch side-effect).md";
    fs::write(home.0.join(path), "hidden-marker").unwrap();
    home.json(&["plan", "--skill", path], "", 0);
    assert!(!home.0.join("side-effect").exists());
    symlink(path, home.0.join("linked.md")).unwrap();
    for args in [
        &["plan", "--skill", "linked.md"][..],
        &["plan", "--skill", "../outside.md"],
        &["plan", "--skill", "/etc/hosts"],
        &["plan", "--without-skill"],
        &[
            "plan",
            "--skill",
            "-",
            "--without-skill",
            "--pack",
            "cli-maintenance",
        ],
        &["plan", "--skill", path, "--tests", "0"],
        &["plan", "--skill", path, "--tests", "11"],
        &["review", "\x1b[2Jhidden-marker"],
        &["plan", "--skill", path, "--tests", "1", "--tests", "2"],
    ] {
        assert_eq!(home.json(args, "", 2)["status"], "invalid");
    }
    for input in ["", "API_KEY=synthetic-token", "warning\x1b[2Jhidden-marker"] {
        home.json(&["plan", "--skill", "-"], input, 2);
    }
    let mut settings = Settings::default();
    settings.execution.model = "api_key=synthetic-token".into();
    let text = serde_json::to_string(&settings)
        .unwrap()
        .replace("api_key", "api\\u005fkey");
    fs::write(home.0.join("settings.json"), text).unwrap();
    home.json(
        &["plan", "--skill", path, "--settings", "settings.json"],
        "",
        2,
    );
    for file in fs::read_dir(home.0.join("history")).unwrap() {
        let body = fs::read(file.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&body).contains("synthetic-token"));
    }
}

#[test]
fn statuses_and_unwritable_stdout_are_distinct() {
    let mut response = Report::complete(json!({}), json!({}), "text".into());
    for (status, code) in [
        (Status::Complete, 0),
        (Status::Invalid, 2),
        (Status::Partial, 3),
        (Status::Failed, 4),
        (Status::Cancelled, 130),
    ] {
        response.status = status;
        assert_eq!(
            response
                .emit(true, &mut io::sink(), &mut io::sink())
                .unwrap(),
            code
        );
    }
    assert!(
        response
            .emit(true, &mut &mut [][..], &mut io::sink())
            .is_err()
    );
}

#[test]
fn a_broken_diagnostic_stream_preserves_the_error_envelope() {
    use mdbench::report::Problem;
    let result = Report::from_result(Err(Problem::invalid("input", "bad\u{200b}\u{e0041}")));
    let mut output = Vec::new();
    assert_eq!(result.emit(true, &mut output, &mut &mut [][..]).unwrap(), 2);
    assert!(!String::from_utf8_lossy(&output).contains(['\u{200b}', '\u{e0041}']));
    let decoded: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(decoded["errors"][0]["message"], "bad\u{200b}\u{e0041}");
}
