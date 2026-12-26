//! Read-only comparisons. A shared label or a pair of unknown controls cannot
//! establish equivalence. Keep the original precision until display.
use crate::{
    draft::Draft,
    identity::{ActivityId, Digest},
    metrics::{Coverage, Direction, Policy},
    plan::review::Review,
    report::Result,
    results,
    run::RunView,
    store::{self, Store},
};
use num_rational::BigRational;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct Controls(BTreeMap<String, Option<Digest>>);

fn digest(value: &impl Serialize) -> store::Result<Digest> {
    Ok(Digest::document(store::encode(value)?.as_bytes()))
}

impl Controls {
    pub(crate) fn freeze(review: &Review, draft: &Draft) -> store::Result<Self> {
        let candidate = &review.candidate;
        let settings = &review.settings;
        let mut controls = BTreeMap::new();
        let members: BTreeMap<_, _> = candidate
            .members()
            .iter()
            .map(|m| (&m.id, (m.revision, m.validation)))
            .collect();
        // The case revision includes the transitive inputs, supplied tools,
        // environment and checks. Sort by case ID, independent of display order.
        for (name, id) in [
            ("cases and inputs", digest(&members)?),
            ("source revision", candidate.source().revision),
            ("selection", candidate.selection()),
            ("runner", digest(&settings.execution)?),
            (
                "permissions and tools",
                digest(&(&review.capabilities, &settings.privileges))?,
            ),
            (
                "limits",
                digest(&(settings.budget, &settings.aggregate, draft.setup().workers))?,
            ),
            ("repetitions", digest(&candidate.repetitions())?),
            ("judge", digest(&(&settings.judge, &settings.projection))?),
            ("grading policy", review.grading_policy()?),
            ("metric", digest(candidate.policy())?),
            ("simulation", Digest::boolean(candidate.simulated())),
        ] {
            controls.insert(name.into(), Some(id));
        }
        let recorded = crate::runtime::supports(review);
        for (name, value) in [
            ("resolved runtime", "recorded-v1"),
            (
                "instruction delivery",
                "explicit instruction, no common prompt/v1",
            ),
            (
                "sampling, reasoning and seed",
                "inapplicable to recorded answers",
            ),
        ] {
            controls.insert(name.into(), recorded.then(|| Digest::text(value)));
        }
        Ok(Self(controls))
    }

    fn differences(&self, other: &Self) -> Vec<String> {
        let keys = self.0.keys().chain(other.0.keys()).collect::<BTreeSet<_>>();
        if keys.is_empty() {
            return vec!["Missing comparison controls".into()];
        }
        keys.into_iter()
            .filter_map(|key| match (self.0.get(key), other.0.get(key)) {
                (Some(Some(a)), Some(Some(b))) => (a != b).then(|| format!("Different {key}")),
                _ => Some(format!("Unknown {key}")),
            })
            .collect()
    }

    pub fn fingerprint(&self) -> store::Result<Option<Digest>> {
        if self.0.is_empty() || self.0.values().any(Option::is_none) {
            return Ok(None);
        }
        digest(self).map(Some)
    }
}

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Change {
    pub amount: String,
    pub unit: String,
    pub interpretation: Option<&'static str>,
}

fn change(value: BigRational, direction: Direction, unit: &str, points: bool) -> Change {
    let order = value.cmp(&BigRational::from_integer(0.into()));
    let interpretation = direction.preference(order).map(|p| match p {
        Ordering::Greater => "improvement",
        Ordering::Less => "regression",
        Ordering::Equal => "unchanged",
    });
    let mut amount = if points {
        results::display(Some(&value))
    } else {
        value.to_string()
    };
    if amount == "0.0" && order != Ordering::Equal {
        amount = value.to_string();
    }
    if order == Ordering::Greater {
        amount.insert(0, '+');
    }
    Change {
        amount,
        unit: unit.into(),
        interpretation,
    }
}

#[derive(Serialize)]
pub struct Stats {
    pub average: Option<String>,
    pub within_case: Option<(u8, u8)>,
    pub trials: Coverage,
}

#[derive(Serialize)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub candidate: Option<Stats>,
    pub baseline: Option<Stats>,
    pub delta: Option<Change>,
}

#[derive(Serialize)]
pub struct Side {
    pub run: ActivityId,
    pub number: i64,
    pub grade_set: Option<Digest>,
    pub policy: Digest,
    pub controls: Option<Digest>,
    pub tests: Coverage,
    pub trials: Coverage,
    pub average: Option<String>,
    pub case_mean_range: Option<(String, String)>,
}

#[derive(Serialize)]
pub struct Comparison {
    pub candidate: Side,
    pub baseline: Side,
    pub collection: &'static str,
    pub observation: &'static str,
    pub simulated: bool,
    pub reasons: Vec<String>,
    pub rows: Vec<Row>,
    pub delta: Option<Change>,
}

fn cases(view: &RunView) -> Vec<results::Case<u8>> {
    view.cases
        .iter()
        .map(|c| results::Case {
            title: c.title.clone(),
            trials: c
                .trials
                .iter()
                .map(|t| results::Trial {
                    answer: None,
                    explanations: vec![],
                    grade: t.score.ok_or(results::Unavailable::Pending),
                })
                .collect(),
        })
        .collect()
}

fn stats(row: &results::Row<'_, u8>) -> Stats {
    Stats {
        average: row.average.as_ref().map(|v| results::display(Some(v))),
        within_case: row.range,
        trials: row.trials,
    }
}

fn side(
    view: &RunView,
    card: &results::Scorecard<'_, u8>,
    controls: Option<&Controls>,
) -> Result<Side> {
    let means = card.rows.iter().filter_map(|row| row.average.as_ref());
    let range = means
        .clone()
        .min()
        .zip(means.max())
        .map(|(a, b)| (results::display(Some(a)), results::display(Some(b))));
    Ok(Side {
        run: view.run.id,
        number: view.number,
        grade_set: view.grade_set,
        policy: view.grading_policy,
        controls: controls.map(Controls::fingerprint).transpose()?.flatten(),
        average: card.average.as_ref().map(|v| results::display(Some(v))),
        case_mean_range: range,
        tests: card.tests,
        trials: card.trials,
    })
}

fn compare(
    a: &RunView,
    b: &RunView,
    left: Option<&Controls>,
    right: Option<&Controls>,
) -> Result<Comparison> {
    let mut reasons = match (left, right) {
        (Some(x), Some(y)) => x.differences(y),
        _ => vec!["Missing comparison controls".into()],
    };
    if a.run.simulated != b.run.simulated {
        reasons.push("Simulation and measured run".into());
    }
    if a.grading_policy != b.grading_policy {
        reasons.push("Different grading policy".into());
    }
    if a.policy != Policy::TenPoint || b.policy != Policy::TenPoint {
        reasons.push("Choose a compatible native metric".into());
    }
    let a_cases = cases(a);
    let b_cases = cases(b);
    let x = results::summarize(&a_cases, |v| *v);
    let y = results::summarize(&b_cases, |v| *v);
    if !x.trials.complete()
        || !y.trials.complete()
        || a.status != "complete"
        || b.status != "complete"
    {
        reasons.push("Missing required trials or unfinished run".into());
    }
    let index = |v: &RunView| {
        v.cases
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id.clone(), i))
            .collect::<BTreeMap<_, _>>()
    };
    let ai = index(a);
    let bi = index(b);
    if ai.len() != a.cases.len()
        || bi.len() != b.cases.len()
        || ai.keys().ne(bi.keys())
        || ai.iter().any(|(k, &i)| {
            bi.get(k)
                .is_none_or(|&j| x.rows[i].trials.planned() != y.rows[j].trials.planned())
        })
    {
        reasons.push("Different cases or repetition counts".into());
    }
    reasons.sort();
    reasons.dedup();
    let delta = |a: Option<&BigRational>, b: Option<&BigRational>| {
        if reasons.is_empty() {
            Some(change(a? - b?, Direction::Higher, "points", true))
        } else {
            None
        }
    };
    let rows = a
        .cases
        .iter()
        .chain(b.cases.iter().filter(|c| !ai.contains_key(&c.id)))
        .map(|c| {
            let left = ai.get(&c.id).map(|&i| &x.rows[i]);
            let right = bi.get(&c.id).map(|&i| &y.rows[i]);
            Row {
                id: c.id.clone(),
                title: c.title.clone(),
                candidate: left.map(stats),
                baseline: right.map(stats),
                delta: delta(
                    left.and_then(|r| r.average.as_ref()),
                    right.and_then(|r| r.average.as_ref()),
                ),
            }
        })
        .collect();
    Ok(Comparison {
        candidate: side(a, &x, left)?,
        baseline: side(b, &y, right)?,
        collection: "historical",
        observation: if x
            .rows
            .iter()
            .chain(&y.rows)
            .all(|r| r.trials.planned() == 1)
        {
            "Single-trial observations"
        } else {
            "Within-case ranges and ranges of case means"
        },
        simulated: a.run.simulated || b.run.simulated,
        rows,
        delta: delta(x.average.as_ref(), y.average.as_ref()),
        reasons,
    })
}

impl Store {
    fn comparison_controls(&self, view: &RunView) -> Result<Option<Controls>> {
        let plan = if let Some(set) = view.grade_set {
            let id: String = self.db.query_row(
                "SELECT plan FROM grade_sets WHERE id=?1 AND run_id=?2",
                params![set.to_string(), view.run.id.to_string()],
                |r| r.get(0),
            )?;
            id.parse().map_err(|_| store::Error::Corrupt)?
        } else {
            view.plan
        };
        let review = self.review(plan)?;
        if review.grading_policy()? != view.grading_policy || review.comparison.is_none() {
            return Ok(None);
        }
        let actual = Controls::freeze(&review, &view.draft)?;
        Ok(review.comparison.filter(|saved| *saved == actual))
    }

    pub fn compare(
        &self,
        run: ActivityId,
        baseline: ActivityId,
        set: Option<Digest>,
        against_set: Option<Digest>,
    ) -> Result<Comparison> {
        let _tx = self
            .db
            .is_autocommit()
            .then(|| self.db.unchecked_transaction())
            .transpose()?;
        let a = self.inspect_set(run, None, set)?;
        let b = self.inspect_set(baseline, None, against_set)?;
        compare(
            &a,
            &b,
            self.comparison_controls(&a)?.as_ref(),
            self.comparison_controls(&b)?.as_ref(),
        )
    }
}

/// A comparison of two already reconciled observations from the same population.
/// Units come from the declared measure. A ratio is not implicitly a percent.
pub fn native_change(
    candidate: &crate::metrics::Measurement,
    baseline: &crate::metrics::Measurement,
) -> Option<Change> {
    use crate::metrics::{Aggregation, CoverageRule, MissingRule, Observation};
    let measure = &candidate.measure;
    let rule = measure.rule.as_ref()?;
    let coverage = candidate.coverage?;
    if measure != &baseline.measure
        || coverage != baseline.coverage?
        || rule.denominator.trim().is_empty()
        || coverage.observed() == 0
        || matches!(rule.aggregation, Aggregation::Other(_))
        || matches!(rule.missing, MissingRule::Other(_))
        || !match rule.coverage {
            CoverageRule::Complete => coverage.complete(),
            CoverageRule::Observed => true,
            CoverageRule::Other(_) => false,
        }
    {
        return None;
    }
    let value = |o: &Observation| match o {
        Observation::Value(f) => Some(BigRational::new(
            f.numerator.into(),
            f.denominator.get().into(),
        )),
        Observation::Missing(_) => None,
    };
    let unit = match measure.unit.as_deref()? {
        "%" | "percent" => "percentage points",
        "" => return None,
        u => u,
    };
    Some(change(
        value(&candidate.observation)? - value(&baseline.observation)?,
        rule.direction,
        unit,
        false,
    ))
}

#[cfg(test)]
mod tests;
