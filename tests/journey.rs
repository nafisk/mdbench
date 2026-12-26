//! No provider, display, network, container engine or external reports needed.
#[path = "support/approved.rs"]
mod approved;
mod support;
use approved::run;
use mdbench::{
    identity::{ActivityId, Digest},
    metrics::*,
    store::{Record, Run, Store},
};
use serde_json::json;
use std::fs;
use support::Home;

#[test]
fn fresh_install_to_saved_pair_and_portable_report() {
    let h = Home::new();
    let plan = h.json(&["plan", "--skill", "-", "--generate"], "hidden-marker", 0);
    assert_eq!(plan["data"]["count"], 10);
    let id = plan["ids"]["plan"].as_str().unwrap();
    let before = h.json(&["list"], "", 0);
    h.json(
        &["run", id, "--approve", id, "--request", "no-grant"],
        "",
        2,
    );
    assert_eq!(before, h.json(&["list"], "", 0));

    let created = run(&h, &plan, "create", 0);
    let draft = created["ids"]["draft"].as_str().unwrap();
    h.json(&["plan", "--draft", draft], "", 2);
    let validation = h.json(&["plan", "--validate", draft], "", 0);
    run(&h, &validation, "validate", 0);
    let frozen = h.json(
        &["plan", "--draft", draft, "--compare-without-skill"],
        "",
        0,
    );
    let pair = run(&h, &frozen, "pair", 0);
    let candidate = pair["ids"]["runs"][0].as_str().unwrap();
    let control = pair["ids"]["runs"][1].as_str().unwrap();
    h.json(&["compare", candidate, "--against", control], "", 0);
    let reopened = h.json(&["show", candidate], "", 0);
    assert_eq!(
        reopened["data"]["trials"],
        json!({"observed":10,"planned":10})
    );
    assert_eq!(
        reopened["data"]["average"],
        pair["data"]["results"][0]["average"]
    );
    let bytes = h.output(&["export", candidate], "").stdout;
    let file = h.0.join("copy.json");
    fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
    let history = h.json(&["list"], "", 0);
    h.json(&["import", "copy.json"], "", 2);
    assert_eq!(history, h.json(&["list"], "", 0));
    fs::write(&file, &bytes).unwrap();
    h.json(&["import", "copy.json"], "", 0);
    assert_eq!(h.output(&["export", "3"], "").stdout, bytes);
    let diff = h.json(&["compare", "3", "--against", candidate], "", 0);
    let metrics = diff["data"]["differences"].as_array().unwrap();
    assert!(!metrics.is_empty() && metrics.iter().all(|m| m["change"]["amount"] == "0"));
    assert_eq!(reopened, h.json(&["show", candidate], "", 0));
}

// Exercise a second source, runner, grader and history sink with the public data
// types. All runner functions are local, statically linked test code.
fn evaluate(
    source: &[(&str, &str)],
    runner: fn(&str) -> String,
    grader: fn(&str, &str) -> bool,
    save: impl FnOnce(Record),
) {
    let matched = source
        .iter()
        .filter(|(input, expected)| grader(&runner(input), expected))
        .count();
    let run = Run {
        id: ActivityId::new().unwrap(),
        parent: None,
        started: 1,
        title: "Normalize text".into(),
        version: "1".into(),
        suite: Digest::text(&json!(source).to_string()),
        skill: None,
        settings: Digest::text("trim-exact"),
        trials: source.len(),
        simulated: true,
    };
    let score = Measurement {
        measure: Measure {
            name: "exact".into(),
            unit: Some("matches".into()),
            rule: None,
        },
        observation: Observation::Value(
            Fraction::new(matched as i64, source.len() as u64).unwrap(),
        ),
        sample_count: Some(source.len() as u64),
        coverage: Coverage::new(source.len(), source.len()),
    };
    save(Record::new(run, vec![score]));
}

#[test]
fn independent_native_results_reopen_from_memory_and_disk() {
    let h = Home::new();
    let source = [
        (" old ", "old"),
        ("e\u{301}", "é"),
        (" two  words", "two  words"),
    ];
    let runner = |input: &str| input.trim().to_owned();
    let mut memory = vec![];
    evaluate(&source, runner, str::eq, |r| memory.push(r));
    let expected = &memory[0];
    assert_eq!(
        expected.measurements[0].observation,
        Observation::Value(Fraction::new(2, 3).unwrap())
    );
    let path = h.0.join("history");
    evaluate(&source, runner, str::eq, |r| {
        Store::open(&path).unwrap().save(&r).unwrap();
    });
    let db = Store::open(&path).unwrap();
    let actual = db
        .get(db.history().unwrap()[0].as_ref().unwrap().id)
        .unwrap();
    assert_eq!(actual.run.suite, expected.run.suite);
    assert_eq!(actual.measurements, expected.measurements);
    let public = h.json(&["export", "1"], "", 0);
    assert_eq!(public["data"]["reported"], json!(expected.measurements));
    assert!(public["data"]["fingerprint"].is_null());
}
