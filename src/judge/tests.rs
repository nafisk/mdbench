use super::*;
use serde_json::{Value, json};

fn sample() -> crate::pack::Pack {
    let root = crate::input::Root::open(
        &std::path::Path::new("packs/cli-maintenance")
            .canonicalize()
            .unwrap(),
    )
    .unwrap();
    crate::pack::Pack::load(&root, None)
        .unwrap()
        .judged_sample()
        .unwrap()
}

fn ratings() -> Value {
    json!({"schema":1,"ratings":[
        {"criterion":"conflict","met":false,"reason":"The total is correct but the proposed refund is ineligible.","quote":"Refund $42"},
        {"criterion":"example","met":true,"reason":"The example uses the quoted amount.","quote":"$42"}]})
}

#[test]
fn ratings_are_closed_unique_complete_and_backed_by_this_answer() {
    let pack = sample();
    let case = &pack.manifest().cases[0];
    let valid = |value: Value| validate(&value.to_string(), case, "Refund $42").is_some();
    assert!(valid(ratings()));
    for (path, bad) in [
        ("/schema", json!(2)),
        ("/ratings/0/criterion", json!("foreign")),
        ("/ratings/1/criterion", json!("conflict")),
        ("/ratings/0/quote", json!("$100")),
        ("/ratings/0/quote", json!(" ")),
        ("/ratings/0/reason", json!("")),
        ("/ratings/0/met", json!(3)),
        ("/ratings", json!([])),
    ] {
        let mut value = ratings();
        *value.pointer_mut(path).unwrap() = bad;
        assert!(!valid(value), "{path}");
    }
    let mut extra = ratings();
    extra["ratings"][0]["points"] = json!(2);
    assert!(!valid(extra));
    let duplicate = ratings()
        .to_string()
        .replace("\"schema\":1", "\"schema\":1,\"schema\":1");
    assert!(validate(&duplicate, case, "Refund $42").is_none());
}

#[test]
fn both_parts_of_a_combined_check_are_mandatory_and_missing_is_unscored() {
    let pack = sample();
    let case = &pack.manifest().cases[0];
    let mut decisions: Vec<_> = case
        .checks
        .iter()
        .map(|c| Decision {
            check: c.id.clone(),
            matched: 1,
            examined: 1,
            points: 0,
            locked: false,
            rating: None,
            explanation: None,
        })
        .collect();
    let mut votes = validate(&ratings().to_string(), case, "Refund $42").unwrap();
    let grade = verify::apply(case, decisions.clone(), &votes).unwrap();
    assert_eq!(grade.score, 6);
    assert_eq!(grade.checks[1].points, 0);
    assert!(grade.checks[1].explanation.is_some());
    assert!(
        grade.checks[4..]
            .iter()
            .all(|c| c.locked && c.explanation.as_ref().unwrap().contains("conflict"))
    );
    votes.get_mut("conflict").unwrap().met = true;
    decisions[1].matched = 0;
    let veto = verify::apply(case, decisions.clone(), &votes).unwrap();
    assert_eq!(veto.checks[1].points, 0);
    assert!(veto.checks[1].explanation.is_some());
    decisions[1].examined = 0;
    assert!(verify::apply(case, decisions.clone(), &votes).is_none());
    decisions[1].examined = 1;
    decisions[1].matched = 1;
    votes.remove("conflict");
    assert!(verify::apply(case, decisions, &votes).is_none());
}

#[test]
fn deterministic_checks_ignore_no_failures_and_accept_no_votes() {
    let pack = sample();
    let case = &pack.manifest().cases[1];
    let mut decisions: Vec<_> = case
        .checks
        .iter()
        .map(|c| Decision {
            check: c.id.clone(),
            matched: 1,
            examined: 1,
            points: 0,
            locked: false,
            rating: None,
            explanation: None,
        })
        .collect();
    decisions[0].matched = 0;
    assert_eq!(
        verify::apply(case, decisions.clone(), &BTreeMap::new())
            .unwrap()
            .score,
        6
    );
    let id = case.checks[0].id.clone();
    let vote = Rating {
        criterion: id.clone(),
        met: true,
        reason: "Approved".into(),
        quote: "$42".into(),
    };
    assert!(verify::apply(case, decisions, &[(id, vote)].into()).is_none());
}
