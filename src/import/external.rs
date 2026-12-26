//! Shared protections and portable projection for externally reported trials.
use super::*;
use crate::report::export::{Selection, Source};
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;

pub(super) fn parse<T: DeserializeOwned>(text: &str) -> Result<T> {
    if text.len() > input::FILE_LIMIT || !structured::unique(text) {
        return Err(invalid());
    }
    input::check_text(text)?;
    let _: serde_json::Value = store::decode(text).map_err(|_| invalid())?;
    serde_json::from_str(text).map_err(|_| invalid())
}

// Preserve decimal spelling through conversion. Never round an upstream number via f64.
pub(super) fn number(raw: &RawValue) -> Result<Fraction> {
    let s = raw.get();
    let (digits, exp) = match s.split_once(['e', 'E']) {
        Some((d, e)) => (d, e.parse::<i32>().map_err(|_| invalid())?),
        None => (s, 0),
    };
    let places = digits.split_once('.').map_or(0, |(_, d)| d.len() as i32);
    let shift = exp
        .checked_sub(places)
        .filter(|n| (-19..=18).contains(n))
        .ok_or_else(invalid)?;
    let mut n = digits
        .replace('.', "")
        .parse::<i64>()
        .map_err(|_| invalid())?;
    n = n
        .checked_mul(10_i64.pow(shift.max(0) as u32))
        .ok_or_else(invalid)?;
    Fraction::new(n, 10_u64.pow((-shift).max(0) as u32)).ok_or_else(invalid)
}

pub(super) fn value(name: &str, unit: Option<&str>, raw: &RawValue) -> Result<Measurement> {
    Ok(Measurement {
        measure: Measure {
            name: name.into(),
            unit: unit.map(String::from),
            rule: None,
        },
        observation: Observation::Value(number(raw)?),
        sample_count: None,
        coverage: None,
    })
}

pub(super) fn document(adapter: &str, name: &str) -> Document {
    Document{
        format:"mdbench_report".into(),schema:1,
        source:Source{adapter:adapter.into(),name:name.into(),..Source::default()},
        selection:Selection{label:Some(Label::Subset),..Selection::default()},
        status:None,tests:None,trials:None,controls:None,fingerprint:None,
        cases:vec![],reported:vec![],rounding:BTreeMap::new(),
        omissions:vec!["Answers, logs, local paths, credentials and executable assets omitted.".into()],
        limitations:vec!["Externally reported. No runnable pack, regrade evidence or verified comparison controls. Difficulty unmeasured.".into()],
    }
}

pub(super) fn finish(mut doc: Document) -> Result<Inspection> {
    let n = doc.cases.len();
    if n == 0 {
        return Err(invalid());
    }
    let mut observed = 0;
    let mut planned = 0;
    let mut tested = 0;
    let repetitions = doc.cases[0].trials.len();
    for case in &doc.cases {
        let count = case
            .trials
            .iter()
            .filter(|t| {
                t.failure.is_none()
                    && t.measurements
                        .iter()
                        .any(|m| matches!(m.observation, Observation::Value(_)))
            })
            .count();
        tested += usize::from(count > 0);
        observed += count;
        planned += case.trials.len();
    }
    doc.selection.selected = Some(n);
    if doc.cases.iter().all(|c| c.trials.len() == repetitions) {
        doc.selection.repetitions = Some(repetitions);
    }
    doc.tests = Coverage::new(tested, n);
    doc.trials = Coverage::new(observed, planned);
    reconcile(doc)
}
