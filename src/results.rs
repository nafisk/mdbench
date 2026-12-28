//! Ordered, read-only views over the planned trials, including those with no grade.
use crate::{
    metrics::{Coverage, Measurement},
    score::Points,
};
use num_rational::BigRational;

#[derive(Debug)]
pub struct Explanation {
    pub criterion: String,
    pub reason: String,
    pub evidence: Vec<String>,
}

#[derive(Debug)]
pub enum Unavailable {
    Pending,
    Running,
    Interrupted,
    Timeout,
    Failed(String),
}

#[derive(Debug)]
pub struct Trial<G> {
    pub answer: Option<String>,
    pub explanations: Vec<Explanation>,
    pub grade: Result<G, Unavailable>,
}

#[derive(Debug)]
pub struct Case<G> {
    pub title: String,
    /// One entry per planned repetition, including pending and failed trials.
    pub trials: Vec<Trial<G>>,
}

/// Preserve each native observation and its own coverage, including reported totals.
/// Only the initial rubric has a built-in mean of case means.
#[derive(Debug)]
pub struct NativeResults {
    pub rows: Vec<Case<Vec<Measurement>>>,
    pub reported: Vec<Measurement>,
}

pub type Row<'a, G = Points> = CaseScore<&'a Case<G>>;
pub type Scorecard<'a, G = Points> = Summary<&'a Case<G>>;

#[derive(Debug)]
pub struct CaseScore<C> {
    pub case: C,
    pub trials: Coverage,
    pub average: Option<BigRational>,
    pub range: Option<(u8, u8)>,
}

#[derive(Debug)]
pub struct Summary<C> {
    pub rows: Vec<CaseScore<C>>,
    pub tests: Coverage,
    pub trials: Coverage,
    pub average: Option<BigRational>,
}

fn mean(total: BigRational, count: usize) -> Option<BigRational> {
    (count != 0).then(|| total / BigRational::from_integer(count.into()))
}

pub fn scorecard(cases: &[Case<Points>]) -> Scorecard<'_> {
    summarize(cases.iter().map(|case| {
        (
            case,
            case.trials
                .iter()
                .map(|trial| trial.grade.as_ref().ok().map(Points::total)),
        )
    }))
}

pub(crate) fn summarize<C, I: ExactSizeIterator<Item = Option<u8>>>(
    cases: impl Iterator<Item = (C, I)>,
) -> Summary<C> {
    let rows: Vec<_> = cases
        .map(|(case, scores)| {
            let planned = scores.len();
            let mut total = 0u128;
            let mut count = 0;
            let mut range: Option<(u8, u8)> = None;
            for score in scores.flatten() {
                total += u128::from(score);
                count += 1;
                range = Some(match range {
                    None => (score, score),
                    Some((low, high)) => (low.min(score), high.max(score)),
                });
            }
            CaseScore {
                case,
                trials: Coverage::new(count, planned).expect("subset of planned trials"),
                average: mean(BigRational::from_integer(total.into()), count),
                range,
            }
        })
        .collect();
    let scored = rows.iter().filter_map(|row| row.average.as_ref());
    let count = scored.clone().count();
    let average = mean(scored.sum(), count);
    let planned = rows.iter().map(|row| row.trials.planned()).sum();
    let observed = rows.iter().map(|row| row.trials.observed()).sum();
    Summary {
        tests: Coverage::new(count, rows.len()).expect("subset of planned tests"),
        trials: Coverage::new(observed, planned).expect("subset of planned trials"),
        rows,
        average,
    }
}

/// Round once, to tenths with ties away from zero. Keep calculations exact upstream.
pub fn display(value: Option<&BigRational>) -> String {
    let Some(value) = value else {
        return "—".into();
    };
    let tenths = (value * BigRational::from_integer(10.into()))
        .round()
        .to_integer();
    let sign = if tenths < 0.into() { "-" } else { "" };
    let magnitude = tenths.magnitude();
    format!("{sign}{}.{}", magnitude / 10u8, magnitude % 10u8)
}
