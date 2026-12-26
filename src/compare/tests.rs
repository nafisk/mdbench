use super::*;
use crate::{
    input::Root,
    metrics::*,
    pack::Pack,
    run::{TestView, TrialView},
    store::Run,
};

fn demo(scores: [u8; 10]) -> RunView {
    let root = Root::open(
        &std::path::Path::new("packs/cli-maintenance")
            .canonicalize()
            .unwrap(),
    )
    .unwrap();
    let pack = Pack::load(&root, None).unwrap();
    let draft = Draft::select(&[&pack], Default::default(), |_, _| true).unwrap();
    let pin = Digest::text("demo");
    let cases = scores
        .iter()
        .zip(draft.rows())
        .map(|(&n, item)| TestView {
            id: item.id.clone(),
            title: item.title.clone(),
            average: Some(n.to_string()),
            trials: vec![TrialView {
                trial: ActivityId::new().unwrap(),
                repetition: 1,
                attempts: vec![],
                judging: vec![],
                score: Some(n),
                reason: None,
            }],
        })
        .collect();
    let run = Run {
        id: ActivityId::new().unwrap(),
        parent: None,
        started: 1,
        title: "Demo".into(),
        version: "1".into(),
        suite: pin,
        skill: None,
        settings: pin,
        trials: 10,
        simulated: true,
    };
    let full = Coverage::new(10, 10).unwrap();
    RunView {
        provenance: crate::run::Provenance {
            schema_version: None,
            app_version: None,
            skill_available: false,
            observed_use: "unknown".into(),
        },
        run,
        number: 1,
        plan: pin,
        grade_set: None,
        grading_policy: pin,
        policy: Policy::TenPoint,
        measurements: vec![],
        status: "complete".into(),
        reason: None,
        cases,
        average: None,
        tests: full,
        trials: full,
        draft,
    }
}

#[test]
fn historical_changes_match_by_identity_and_block_incomplete_or_unverifiable_controls() {
    let a = demo([10, 6, 8, 8, 9, 8, 10, 8, 9, 8]);
    let mut b = demo([8, 10, 6, 8, 8, 8, 8, 8, 8, 8]);
    b.cases.reverse();
    let pin = Digest::text("sample");
    let known = Controls(BTreeMap::from([("runner".into(), Some(pin))]));
    let diff =
        |b: &RunView, controls: &Controls| compare(&a, b, Some(&known), Some(controls)).unwrap();
    let result = diff(&b, &known);
    assert_eq!(result.collection, "historical");
    assert_eq!(result.delta.unwrap().amount, "+0.4");
    assert_eq!(result.rows[1].delta.as_ref().unwrap().amount, "-4.0");
    assert_eq!(
        result.rows[1].delta.as_ref().unwrap().interpretation,
        Some("regression")
    );
    let unknown = Controls(BTreeMap::from([("runner".into(), None)]));
    assert!(
        compare(&a, &b, Some(&unknown), Some(&unknown))
            .unwrap()
            .delta
            .is_none()
    );
    let changed = Controls(BTreeMap::from([(
        "runner".into(),
        Some(Digest::text("other")),
    )]));
    assert!(diff(&b, &changed).delta.is_none());
    b.run.simulated = false;
    assert!(diff(&b, &known).delta.is_none());
    b.run.simulated = true;
    b.grading_policy = Digest::text("other judge");
    assert!(diff(&b, &known).delta.is_none());
    b.grading_policy = a.grading_policy;
    let old = std::mem::replace(&mut b.cases[0].id, "successor".into());
    let unmatched = diff(&b, &known);
    assert_eq!(unmatched.rows.len(), 11);
    assert!(unmatched.delta.is_none());
    b.cases[0].id = old;
    b.cases[0].trials[0].score = None;
    let partial = diff(&b, &known);
    assert_eq!(partial.baseline.trials.observed(), 9);
    assert!(partial.delta.is_none() && partial.rows.iter().all(|r| r.delta.is_none()));
}

#[test]
fn single_observation_of_five_has_no_delta_and_ranges_have_different_populations() {
    let mut a = demo([10; 10]);
    let mut b = demo([8; 10]);
    let c = Controls(BTreeMap::from([(
        "runner".into(),
        Some(Digest::text("sample")),
    )]));
    for view in [&mut a, &mut b] {
        view.cases.truncate(1);
        for repetition in 2..=5 {
            view.cases[0].trials.push(TrialView {
                trial: ActivityId::new().unwrap(),
                repetition,
                attempts: vec![],
                judging: vec![],
                score: Some(6),
                reason: None,
            });
        }
    }
    let full = compare(&a, &b, Some(&c), Some(&c)).unwrap();
    assert_eq!(
        full.rows[0].candidate.as_ref().unwrap().within_case,
        Some((6, 10))
    );
    assert_eq!(
        full.candidate.case_mean_range,
        Some(("6.8".into(), "6.8".into()))
    );
    for trial in &mut a.cases[0].trials[1..] {
        trial.score = None;
    }
    let partial = compare(&a, &b, Some(&c), Some(&c)).unwrap();
    assert_eq!(partial.candidate.trials, Coverage::new(1, 5).unwrap());
    assert!(partial.delta.is_none());
}

#[test]
fn native_changes_respect_polarity_and_units() {
    let value = |unit: &str, n, direction| Measurement {
        measure: Measure {
            name: "observed".into(),
            unit: Some(unit.into()),
            rule: Some(Rule {
                direction,
                denominator: "tasks".into(),
                aggregation: Aggregation::Mean,
                missing: MissingRule::Unavailable,
                coverage: CoverageRule::Complete,
            }),
        },
        observation: Observation::Value(Fraction::new(n, 1).unwrap()),
        sample_count: Some(10),
        coverage: Coverage::new(10, 10),
    };
    for unit in ["ms", "%"] {
        let a = value(unit, 9, Direction::Lower);
        let b = value(unit, 12, Direction::Lower);
        let d = native_change(&a, &b).unwrap();
        assert_eq!(d.amount, "-3");
        assert_eq!(
            d.unit,
            if unit == "%" {
                "percentage points"
            } else {
                "ms"
            }
        );
        assert_eq!(d.interpretation, Some("improvement"));
    }
    for dir in [Direction::Unknown, Direction::Higher] {
        let a = value("binary", 1, dir);
        let mut b = value("binary", 0, dir);
        let d = native_change(&a, &b).unwrap();
        assert_eq!(d.amount, "+1");
        assert_eq!(d.interpretation.is_some(), dir == Direction::Higher);
        b.coverage = Coverage::new(9, 10);
        assert!(native_change(&a, &b).is_none());
    }
}
