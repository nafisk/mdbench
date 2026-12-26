use super::*;
use serde_json::{Value, json};

fn example() -> Value {
    let reward = |n: i64, d: u64, count: u64| {
        json!({
        "measure":{"name":"latency","unit":"ms","rule":{"aggregation":"mean","missing":"exclude",
            "direction":"lower","denominator":"trials","coverage":"complete"}},
        "observation":{"value":{"numerator":n,"denominator":d}},
        "sample_count":count,"coverage":{"observed":count,"planned":count}})
    };
    let trial = |id: &str, n| {
        json!({"id":id,"attempts":[
        {"id":"a","stage":"execution","failure":"timeout","state":"failed"},
        {"id":"b","stage":"execution","state":"complete"}],"measurements":[reward(n,100,1)]})
    };
    json!({"format":"mdbench_report","schema":1,"source":{"adapter":"offline","name":"suite","run":"r","simulated":false},
        "selection":{"label":"subset","total":86,"selected":1,"filters":{"ref":"https://example.invalid"},"excluded":{"b":"filter"},"repetitions":2},
        "status":"complete","tests":{"observed":1,"planned":1},"trials":{"observed":2,"planned":2},
        "cases":[{"id":"case","revision":"rev","trials":[trial("left",-102),trial("right",-103)]}],
        "reported":[reward(-103,100,2)],"rounding":{"latency":2},"omissions":[],"limitations":[]})
}

fn inspect(v: &Value) -> Inspection {
    read(&v.to_string()).unwrap()
}

#[test]
fn retry_order_changes_no_totals_and_negative_ties_round_away() {
    let mut v = example();
    let a = inspect(&v);
    assert_eq!(
        a.recomputed[0].observation,
        Observation::Value(Fraction::new(-41, 40).unwrap())
    );
    assert!(a.reasons.iter().all(|s| !s.contains("total")));
    assert!(!a.comparable()); // Controls weren't supplied.
    v["cases"][0]["trials"].as_array_mut().unwrap().reverse();
    v["cases"][0]["trials"][0]["attempts"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(a.recomputed, inspect(&v).recomputed);
    for (pointer, bad) in [
        ("/reported/0/observation/value/numerator", json!(-102)),
        ("/reported/0/sample_count", json!(3)),
        ("/rounding/latency", json!(3)),
    ] {
        let mut bad_doc = v.clone();
        *bad_doc.pointer_mut(pointer).unwrap() = bad;
        let checked = inspect(&bad_doc);
        assert!(checked.reasons.iter().any(|s| s.contains("total")));
        assert_eq!(checked.recomputed, a.recomputed);
    }
}

#[test]
fn bad_keys_and_credentials_are_rejected_before_retention() {
    let v = example();
    for (p, replacement) in [
        ("/cases/0/trials/0/id", json!("right")),
        ("/cases/0/trials/1/attempts/1/id", json!("a")),
        ("/reported/0/observation/value/denominator", json!(0)),
        ("/schema", json!(2)),
        ("/rounding/latency", json!(19)),
    ] {
        let mut d = v.clone();
        *d.pointer_mut(p).unwrap() = replacement;
        assert!(read(&d.to_string()).is_err());
    }
    assert!(
        read(
            &v.to_string()
                .replace("\"schema\":1", "\"schema\":1,\"schema\":1")
        )
        .is_err()
    );
    assert!(read(&v.to_string().replace("suite", "Bearer\\u0020synthetic")).is_err());
    let mut d = v.clone();
    d["cases"][0]["trials"][0]["answer"] = "private body".into();
    assert!(read(&d.to_string()).is_err());
    assert!(read(&" ".repeat(input::FILE_LIMIT + 1)).is_err());
}

#[test]
fn missing_ids_exclusions_and_unknown_rules_remain_inspectable() {
    let mut d = example();
    d["cases"][0]["id"] = json!("b");
    d["cases"][0]["trials"][1]["id"] = Value::Null;
    d["reported"][0]["measure"]["rule"] = Value::Null;
    d["tests"]["planned"] = json!(2);
    let a = inspect(&d);
    for expected in ["Missing stable", "excluded", "definitions", "coverage"] {
        assert!(a.reasons.iter().any(|s| s.contains(expected)));
    }
    assert_eq!(a.document.reported[0].measure.rule, None);
    assert!(!a.comparable());
}

#[test]
fn ratio_uses_original_denominators_and_zero_is_an_observation() {
    let mut v = example();
    for p in [
        "/reported/0",
        "/cases/0/trials/0/measurements/0",
        "/cases/0/trials/1/measurements/0",
    ] {
        let item = v.pointer_mut(p).unwrap();
        item["measure"]["rule"]["aggregation"] = json!("ratio_of_sums");
        item["measure"]["rule"]["direction"] = json!("unknown");
    }
    v["cases"][0]["trials"][0]["measurements"][0]["observation"]["value"] =
        json!({"numerator":0,"denominator":3});
    let a = inspect(&v);
    assert_eq!(
        a.recomputed[0].observation,
        Observation::Value(Fraction::new(-1, 1).unwrap())
    );
    assert_eq!(
        a.recomputed[0].measure.rule.as_ref().unwrap().direction,
        Direction::Unknown
    );
}
