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

#[derive(Debug)]
pub struct Row<'a, G = Points> {
    pub case: &'a Case<G>,
    pub trials: Coverage,
    pub average: Option<BigRational>,
    pub range: Option<(u8, u8)>,
}

#[derive(Debug)]
pub struct Scorecard<'a, G = Points> {
    pub rows: Vec<Row<'a, G>>,
    pub tests: Coverage,
    pub trials: Coverage,
    pub average: Option<BigRational>,
}

fn mean(total: BigRational, count: usize) -> Option<BigRational> {
    (count != 0).then(|| total / BigRational::from_integer(count.into()))
}

impl<G> Case<G> {
    fn row(&self, total: fn(&G) -> u8) -> Row<'_, G> {
        let scores = self
            .trials
            .iter()
            .filter_map(|trial| trial.grade.as_ref().ok().map(total));
        let mut total = 0u128;
        let mut count = 0;
        let mut range: Option<(u8, u8)> = None;
        for score in scores {
            total += u128::from(score);
            count += 1;
            range = Some(match range {
                None => (score, score),
                Some((low, high)) => (low.min(score), high.max(score)),
            });
        }
        Row {
            case: self,
            trials: Coverage::new(count, self.trials.len()).expect("subset of planned trials"),
            average: mean(BigRational::from_integer(total.into()), count),
            range,
        }
    }
}

pub fn scorecard(cases: &[Case<Points>]) -> Scorecard<'_> {
    summarize(cases, Points::total)
}

pub(crate) fn summarize<G>(cases: &[Case<G>], total: fn(&G) -> u8) -> Scorecard<'_, G> {
    let rows: Vec<_> = cases.iter().map(|case| case.row(total)).collect();
    let scored = rows.iter().filter_map(|row| row.average.as_ref());
    let count = scored.clone().count();
    let average = mean(scored.sum(), count);
    let planned = rows.iter().map(|row| row.trials.planned()).sum();
    let observed = rows.iter().map(|row| row.trials.observed()).sum();
    Scorecard {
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
