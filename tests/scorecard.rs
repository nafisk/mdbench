use mdbench::{
    metrics::{Coverage, Fraction, Measure, Measurement, Observation},
    results::{Case, Explanation, NativeResults, Trial, Unavailable, display, scorecard},
    score::{Points, Rubric, binary},
};
use num_rational::BigRational;

fn points(n: u8) -> Points {
    let grade = Rubric {
        required: std::array::from_fn(|i| binary(Some(n >= 2 * (i + 1) as u8))),
        improvements: [binary(Some(n >= 9)), binary(Some(n >= 10))],
    }
    .score()
    .unwrap();
    assert_eq!(grade.total(), n);
    grade
}

fn case(title: &str, scores: &[Option<u8>]) -> Case<Points> {
    Case {
        title: title.into(),
        trials: scores
            .iter()
            .map(|score| Trial {
                grade: score.map(points).ok_or(Unavailable::Timeout),
                answer: score.map(|_| "recorded response".into()),
                explanations: vec![],
            })
            .collect(),
    }
}

#[test]
fn reproduces_both_historical_runs_in_order() {
    for (column, total, shown, row2) in [(1, 80, "8.0", 10), (2, 84, "8.4", 6)] {
        let mut cases: Vec<_> = include_str!("fixtures/scorecard/historical.tsv")
            .lines()
            .skip(1)
            .map(|line| {
                let fields: Vec<_> = line.split('\t').collect();
                case(fields[0], &[Some(fields[column].parse().unwrap())])
            })
            .collect();
        cases[1].trials[0].explanations.push(Explanation {
            criterion: "Conflicting winners".into(),
            reason: if row2 == 6 {
                "Kept the last row."
            } else {
                "Rejected the conflict."
            }
            .into(),
            evidence: vec!["restore.csv lines 2 and 3".into()],
        });
        let card = scorecard(&cases);
        assert_eq!(
            card.average,
            Some(BigRational::new(total.into(), 10.into()))
        );
        assert_eq!(display(card.average.as_ref()), shown);
        assert_eq!(card.tests, Coverage::new(10, 10).unwrap());
        assert!(card.trials.complete());
        let row = &card.rows[1];
        assert_eq!(row.case.title, "Conflicting rows");
        assert_eq!(row.range, Some((row2, row2)));
        assert_eq!(
            row.case.trials[0].explanations[0].evidence,
            ["restore.csv lines 2 and 3"]
        );
    }
}

#[test]
fn failed_grading_preserves_the_answer_and_zero_counts() {
    let mut cases = [
        case("a", &[Some(0)]),
        case("b", &[Some(8)]),
        case("c", &[None]),
    ];
    let trial = &mut cases[2].trials[0];
    trial.answer = Some("saved answer".into());
    trial.grade = Err(Unavailable::Failed("invalid rating".into()));
    let card = scorecard(&cases);
    assert_eq!(display(card.average.as_ref()), "4.0");
    assert_eq!(card.tests, Coverage::new(2, 3).unwrap());
    let failed = &card.rows[2];
    assert_eq!(display(failed.average.as_ref()), "—");
    assert_eq!(
        failed.case.trials[0].answer.as_deref(),
        Some("saved answer")
    );
    assert!(
        matches!(&failed.case.trials[0].grade,Err(Unavailable::Failed(s)) if s=="invalid rating")
    );
    assert_eq!(display(scorecard(&cases[2..]).average.as_ref()), "—");
}

#[test]
fn partial_and_unequal_repetitions_keep_equal_case_weight() {
    let cases = [
        case("a", &[Some(10), None, None, None, None]),
        case("b", &[Some(0), Some(0), Some(8)]),
    ];
    let partial = scorecard(&cases[..1]);
    assert_eq!(partial.trials, Coverage::new(1, 5).unwrap());
    assert_eq!(display(partial.average.as_ref()), "10.0");
    let card = scorecard(&cases);
    assert_eq!(card.tests, Coverage::new(2, 2).unwrap());
    assert_eq!(card.trials, Coverage::new(4, 8).unwrap());
    assert_eq!(card.rows[1].range, Some((0, 8)));
    assert_eq!(card.average, Some(BigRational::new(19.into(), 3.into())));
    assert_eq!(display(card.average.as_ref()), "6.3");
}

#[test]
fn rounding_is_symmetric_and_does_not_emit_negative_zero() {
    for (n, expected) in [(125, "1.3"), (-125, "-1.3"), (-4, "0.0"), (995, "10.0")] {
        assert_eq!(
            display(Some(&BigRational::new(n.into(), 100.into()))),
            expected
        );
    }
}

#[test]
fn native_values_retain_their_own_scale_and_coverage() {
    let latency = Measurement {
        measure: Measure {
            name: "latency".into(),
            unit: Some("ms".into()),
            rule: None,
        },
        observation: Observation::Value(Fraction::new(375, 1).unwrap()),
        sample_count: Some(100),
        coverage: Coverage::new(12, 86),
    };
    let card = NativeResults {
        rows: vec![Case {
            title: "restore".into(),
            trials: vec![Trial {
                answer: None,
                explanations: vec![],
                grade: Ok(vec![latency.clone()]),
            }],
        }],
        reported: vec![latency.clone()],
    };
    assert_eq!(card.rows[0].trials[0].grade.as_ref().unwrap()[0], latency);
    assert_eq!(card.reported[0].coverage, Coverage::new(12, 86));
}

#[test]
fn unrelated_trial_counts_can_exceed_machine_denominators() {
    let counts = [
        71, 73, 79, 83, 89, 97, 101, 103, 107, 109, 113, 127, 131, 137, 139, 149, 151, 157, 163,
        167, 173,
    ];
    let mut cases: Vec<_> = counts
        .iter()
        .map(|&n| {
            let mut scores = vec![Some(0); n];
            scores[0] = Some(2);
            case(&format!("case {n}"), &scores)
        })
        .collect();
    let average = scorecard(&cases).average.unwrap();
    assert!(average.denom().bits() > 128);
    cases.reverse();
    assert_eq!(scorecard(&cases).average, Some(average));
}
