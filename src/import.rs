//! Inert report readers. A parsed claim is distinct from an independently checked value.
pub mod benchflow;
mod external;
pub mod harbor;
mod saved;
use crate::{
    draft::Label,
    evidence::structured,
    input,
    metrics::*,
    report::{
        Problem, Result,
        export::{Document, Trial},
    },
    store,
};
use num_rational::BigRational;
pub use saved::{Difference, ReportComparison};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
pub struct Inspection {
    pub document: Document,
    pub recomputed: Vec<Measurement>,
    pub reasons: BTreeSet<String>,
}
impl Inspection {
    pub fn comparable(&self) -> bool {
        self.reasons.is_empty()
    }
}

fn invalid() -> Problem {
    Problem::invalid(
        "report",
        "Choose an unambiguous, bounded, supported public report.",
    )
}
pub fn read(text: &str) -> Result<Inspection> {
    if text.len() > input::FILE_LIMIT || !structured::unique(text) {
        return Err(invalid());
    }
    input::check_text(text)?;
    let doc: Document = store::decode(text).map_err(|_| invalid())?;
    reconcile(doc)
}

fn insert_id<'a>(
    set: &mut BTreeSet<&'a str>,
    id: Option<&'a str>,
    reasons: &mut BTreeSet<String>,
) -> Result<()> {
    match id.filter(|id| !id.trim().is_empty()) {
        None => {
            reasons.insert("Missing stable source, test, trial or attempt ID".into());
        }
        Some(key) if !set.insert(key) => return Err(invalid()),
        _ => {}
    }
    Ok(())
}

fn membership(doc: &Document, reasons: &mut BTreeSet<String>) -> Result<()> {
    let s = &doc.selection;
    let n = doc.cases.len();
    if n == 0
        || s.selected != Some(n)
        || s.total.is_none_or(|total| match s.label {
            Some(Label::Full) => n != total || !s.excluded.is_empty(),
            Some(Label::Subset) => n >= total || n + s.excluded.len() > total,
            Some(Label::Modified) => false,
            None => true,
        })
    {
        reasons.insert("Unknown or inconsistent selection, exclusions or population".into());
    }
    let mut cases = BTreeSet::new();
    let mut tested = 0;
    let mut observed = 0;
    let mut planned = 0;
    for case in &doc.cases {
        insert_id(&mut cases, case.id.as_deref(), reasons)?;
        if case
            .id
            .as_ref()
            .is_some_and(|id| s.excluded.contains_key(id))
        {
            reasons.insert("Selected case listed as excluded".into());
        }
        if case.revision.as_ref().is_none_or(|v| v.trim().is_empty()) {
            reasons.insert("Missing case revision".into());
        }
        if case.trials.is_empty() || s.repetitions != Some(case.trials.len()) {
            reasons.insert("Unknown or inconsistent repetition count".into());
        }
        let before = observed;
        let mut trials = BTreeSet::new();
        let mut repetitions = BTreeSet::new();
        for trial in &case.trials {
            if trial.annotations.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "passed"
                        | "fail_mode"
                        | "audit_action"
                        | "audit_category"
                        | "audit_verdict"
                        | "trial_name"
                        | "exceptions"
                        | "unsupported_rewards"
                )
            }) {
                return Err(invalid());
            }
            insert_id(&mut trials, trial.id.as_deref(), reasons)?;
            if let Some(rep) = trial.repetition {
                if !repetitions.insert(rep) {
                    return Err(invalid());
                }
                if rep == 0 || rep > case.trials.len() {
                    reasons.insert("Inconsistent trial numbering".into());
                }
            }
            let mut attempts = BTreeSet::new();
            for attempt in &trial.attempts {
                insert_id(&mut attempts, attempt.id.as_deref(), reasons)?;
            }
            planned += 1;
            if trial.failure.is_none()
                && trial
                    .measurements
                    .iter()
                    .any(|m| matches!(m.observation, Observation::Value(_)))
            {
                observed += 1;
            }
        }
        tested += usize::from(observed > before);
    }
    if doc.tests != Coverage::new(tested, n) || doc.trials != Coverage::new(observed, planned) {
        reasons.insert("Test or trial coverage disagrees with the rows".into());
    }
    if observed != planned || doc.status.as_deref() != Some("complete") {
        reasons.insert("Required trials or run status incomplete".into());
    }
    Ok(())
}

fn reconcile(doc: Document) -> Result<Inspection> {
    if doc.format != "mdbench_report" || doc.schema != 1 || doc.source.name.trim().is_empty() {
        return Err(invalid());
    }
    store::encode(&doc)?;
    let mut reasons = BTreeSet::new();
    insert_id(
        &mut BTreeSet::new(),
        doc.source.run.as_deref(),
        &mut reasons,
    )?;
    if doc.source.adapter.trim().is_empty()
        || doc
            .source
            .revision
            .as_ref()
            .is_none_or(|s| s.trim().is_empty())
        || doc.source.simulated.is_none()
        || doc.source.grading_policy.is_none()
    {
        reasons.insert("Unknown revision, simulation status or grading policy".into());
    }
    match &doc.controls {
        Some(c)
            if c.complete()
                && c.matches_source(&doc)
                && doc.fingerprint.is_some()
                && c.fingerprint()? == doc.fingerprint => {}
        _ => {
            reasons.insert("Missing or inconsistent comparison controls".into());
        }
    }
    membership(&doc, &mut reasons)?;
    let mut definitions = BTreeMap::new();
    let rows = doc
        .cases
        .iter()
        .flat_map(|case| case.trials.iter().map(|t| &t.measurements));
    for measures in std::iter::once(&doc.reported).chain(rows) {
        let mut names = BTreeSet::new();
        for m in measures {
            let name = &m.measure.name;
            if name.trim().is_empty() || !names.insert(name) {
                return Err(invalid());
            }
            if definitions
                .insert(name, &m.measure)
                .is_some_and(|v| v != &m.measure)
            {
                reasons.insert("Metric definitions disagree".into());
            }
            if definitions.len() > 64 {
                return Err(invalid());
            }
        }
    }
    if definitions.is_empty() {
        reasons.insert("No measurements".into());
    }
    if doc
        .rounding
        .iter()
        .any(|(k, v)| *v > 18 || !definitions.contains_key(k))
    {
        return Err(invalid());
    }
    let mut recomputed = vec![];
    for (name, measure) in definitions {
        let Some(actual) = aggregate(&doc.cases, measure, &mut reasons) else {
            reasons.insert(format!("Cannot reconcile {name}"));
            continue;
        };
        let claimed = doc.reported.iter().find(|m| m.measure == *measure);
        if claimed.is_none_or(|m| !agrees(m, &actual, doc.rounding.get(name).copied())) {
            reasons.insert(format!(
                "Reported total or denominator does not match {name}"
            ));
        }
        recomputed.push(actual);
    }
    Ok(Inspection {
        document: doc,
        recomputed,
        reasons,
    })
}

fn agrees(claimed: &Measurement, actual: &Measurement, precision: Option<u8>) -> bool {
    let (Observation::Value(a), Observation::Value(b)) =
        (&claimed.observation, &actual.observation)
    else {
        return false;
    };
    let expected = match precision {
        None => b.exact(),
        Some(p) => {
            let scale = BigRational::from_integer(10_u64.pow(p.into()).into());
            (b.exact() * &scale).round() / scale
        }
    };
    a.exact() == expected
        && claimed.coverage == actual.coverage
        && claimed
            .sample_count
            .is_none_or(|n| Some(n) == actual.sample_count)
}

fn observation(
    trial: &Trial,
    measure: &Measure,
    reasons: &mut BTreeSet<String>,
) -> Option<Fraction> {
    let m = trial.measurements.iter().find(|m| m.measure == *measure)?;
    let Observation::Value(v) = m.observation else {
        return None;
    };
    if trial.failure.is_some() || m.coverage.is_some_and(|c| !c.complete()) {
        reasons.insert("Value has incomplete trial evidence".into());
    }
    Some(v)
}

fn aggregate(
    cases: &[crate::report::export::Case],
    measure: &Measure,
    reasons: &mut BTreeSet<String>,
) -> Option<Measurement> {
    let rule = measure.rule.as_ref()?;
    if measure.unit.as_ref()?.trim().is_empty()
        || rule.denominator.trim().is_empty()
        || matches!(rule.aggregation, Aggregation::Other(_))
        || matches!(rule.coverage, CoverageRule::Other(_))
        || matches!(rule.missing, MissingRule::Other(_))
    {
        return None;
    }
    // Keep exact arithmetic bounded even for coprime denominators from outside reports.
    let mut bits = 0_u32;
    let mut totals = Vec::new();
    let mut numerator = 0_i128;
    let mut denominator = 0_u128;
    let mut samples = 0_u64;
    let mut planned = 0;
    let mut observed = 0;
    for case in cases {
        let mut values = Vec::new();
        for trial in &case.trials {
            planned += 1;
            let v = match observation(trial, measure, reasons) {
                Some(v) => {
                    observed += 1;
                    v
                }
                None => match rule.missing {
                    MissingRule::Exclude => continue,
                    MissingRule::Zero if rule.aggregation != Aggregation::RatioOfSums => {
                        Fraction::new(0, 1)?
                    }
                    _ => return None,
                },
            };
            numerator += i128::from(v.numerator);
            denominator += u128::from(v.denominator.get());
            let count = trial
                .measurements
                .iter()
                .find(|m| m.measure == *measure)
                .and_then(|m| m.sample_count)
                .unwrap_or(1);
            if count == 0 {
                return None;
            }
            samples = samples.checked_add(count)?;
            if rule.aggregation != Aggregation::RatioOfSums {
                bits += v.denominator.ilog2() + 1;
                if bits > 16384 {
                    return None;
                }
            }
            values.push(v.exact());
        }
        if rule.aggregation == Aggregation::EqualCaseMean {
            if !values.is_empty() {
                totals.push(mean(&values));
            }
        } else {
            totals.extend(values);
        }
    }
    let coverage = Coverage::new(observed, planned)?;
    if !coverage.complete() && rule.coverage == CoverageRule::Complete {
        reasons.insert("Metric requires complete trial coverage".into());
    }
    if totals.is_empty() || observed == 0 {
        return None;
    }
    let value = match rule.aggregation {
        Aggregation::Sum => totals.into_iter().sum(),
        Aggregation::Mean | Aggregation::EqualCaseMean => mean(&totals),
        Aggregation::RatioOfSums => BigRational::new(numerator.into(), denominator.into()),
        Aggregation::Other(_) => return None,
    };
    Some(Measurement {
        measure: measure.clone(),
        observation: Observation::Value(Fraction::compact(&value)?),
        sample_count: Some(samples),
        coverage: Some(coverage),
    })
}

fn mean(values: &[BigRational]) -> BigRational {
    values.iter().sum::<BigRational>() / BigRational::from_integer(values.len().into())
}

#[cfg(test)]
mod tests;
