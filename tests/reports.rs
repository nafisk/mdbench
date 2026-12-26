mod support;
use mdbench::{import::benchflow, metrics::*};
use serde_json::{Value, json};
use std::fs;
use support::Home;

const SELECTED: &str = include_str!("fixtures/reports/benchflow/selected.jsonl");
const RAW: &str = include_str!("fixtures/reports/benchflow/result.json");

#[test]
fn published_selection_keeps_three_distinct_trial_ids_and_an_unknown_revision() {
    let h = Home::new();
    fs::write(h.0.join("board.jsonl"), SELECTED).unwrap();
    let response = h.json(
        &[
            "import",
            "board.jsonl",
            "--format",
            "benchflow-selected-v1.1",
        ],
        "",
        0,
    );
    assert_eq!(response["data"]["comparable"], false);
    let d = &response["data"]["report"]["document"];
    assert_eq!(d["cases"].as_array().unwrap().len(), 1);
    assert_eq!(d["cases"][0]["id"], "offer-letter-generator");
    assert_eq!(d["trials"], json!({"observed":3,"planned":3}));
    assert!(d["selection"]["total"].is_null());
    assert!(d["source"]["revision"].is_null() && d["cases"][0]["revision"].is_null());
    assert_eq!(d["source"]["version"], "v1.1");
    let trials = d["cases"][0]["trials"].as_array().unwrap();
    for (t, id) in trials.iter().zip(["164f1ad3", "67a486d3", "a283a41b"]) {
        assert_eq!(t["id"], id);
        assert_eq!(
            t["measurements"][0]["observation"]["value"],
            json!({"numerator":10,"denominator":10})
        );
        assert_eq!(
            t["measurements"][0]["measure"]["rule"]["direction"],
            "higher"
        );
        assert_eq!(t["measurements"][1]["measure"]["unit"], "tokens");
        assert_eq!(t["measurements"][2]["measure"]["unit"], "s");
    }
    let raw = h.output(&["export", "1"], "");
    let mut copy: Value = serde_json::from_slice(&raw.stdout).unwrap();
    assert_eq!(copy, *d);
    assert!(copy["limitations"].to_string().contains("DOCX"));
    h.json(&["plan", "--from", "1", "--rerun"], "", 2);
    let mut conflict = copy["cases"][0]["trials"][0]["measurements"][0].clone();
    conflict["observation"]["value"]["numerator"] = 0.into();
    conflict["coverage"] = json!({"observed":3,"planned":3});
    conflict["sample_count"] = 3.into();
    copy["reported"] = json!([conflict]);
    fs::write(h.0.join("conflict.json"), copy.to_string()).unwrap();
    let imported = h.json(&["import", "conflict.json"], "", 0);
    assert!(
        imported["data"]["report"]["reasons"]
            .to_string()
            .contains("Reported total")
    );
    assert_eq!(h.json(&["export", "2"], "", 0)["data"], copy);
}

#[test]
fn pinned_trial_profile_preserves_unknown_rewards_and_never_fills_in_a_job() {
    let raw = RAW.replace("\"reward\": 1.0", "\"reward\": 1.0,\"bonus\":-0.25");
    let saved = benchflow::trial(&raw).unwrap();
    let doc = saved.document;
    assert!(doc.source.run.is_none() && doc.source.version.is_none());
    let t = &doc.cases[0].trials[0];
    assert_eq!(t.id.as_deref(), Some("offer-letter-generator__164f1ad3"));
    let bonus = t
        .measurements
        .iter()
        .find(|m| m.measure.name == "bonus")
        .unwrap();
    assert_eq!(bonus.measure.rule, None);
    assert_eq!(
        bonus.observation,
        Observation::Value(Fraction::new(-25, 100).unwrap())
    );
    let cost = t
        .measurements
        .iter()
        .find(|m| m.measure.name == "total_cost_usd")
        .unwrap();
    assert_eq!(
        cost.observation,
        Observation::Value(Fraction::new(50641545, 100000000).unwrap())
    );
    assert!(benchflow::trial(&RAW.replace("1.0", "1.0000000000000000001")).is_err());
    assert!(benchflow::trial(&RAW.replacen('{', "{\"schema_version\":2,", 1)).is_err());
    assert!(benchflow::selected(&SELECTED.replace("v1.1", "v1.2")).is_err());
    assert!(benchflow::selected(&SELECTED.replace("67a486d3", "164f1ad3")).is_err());
    assert!(benchflow::selected(&SELECTED.replacen("maxeffort", "other-run", 1)).is_err());
}
