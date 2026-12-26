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
        if let Some(pilot) = &review.pilot {
            controls.insert("pilot policy".into(), Some(digest(pilot)?));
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

    pub(crate) fn complete(&self) -> bool {
        [
            "cases and inputs",
            "source revision",
            "selection",
            "runner",
            "permissions and tools",
            "limits",
            "repetitions",
            "judge",
            "grading policy",
            "metric",
            "simulation",
            "resolved runtime",
            "instruction delivery",
            "sampling, reasoning and seed",
        ]
        .iter()
        .all(|key| self.0.get(*key).is_some_and(Option::is_some))
    }

    pub(crate) fn matches_source(&self, doc: &crate::report::export::Document) -> bool {
        let field = |k: &str| self.0.get(k).copied().flatten();
        field("source revision").map(|v| v.to_string()) == doc.source.revision
            && field("simulation") == doc.source.simulated.map(Digest::boolean)
            && field("grading policy") == doc.source.grading_policy
            && field("repetitions") == doc.selection.repetitions.and_then(|n| digest(&n).ok())
            && field("selection").map(|v| v.to_string()).as_ref()
                == doc.selection.filters.get("selection")
    }

    pub(crate) fn differences(&self, other: &Self) -> Vec<String> {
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
    pub group: Option<Digest>,
    pub collection: &'static str,
    pub observation: &'static str,
    pub simulated: bool,
    pub reasons: Vec<String>,
    pub rows: Vec<Row>,
    pub delta: Option<Change>,
}

pub(crate) fn cases(view: &RunView) -> Vec<results::Case<u8>> {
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
        group: None,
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
    pub(crate) fn comparison_controls(&self, view: &RunView) -> Result<Option<Controls>> {
        // A fresh grant may finish a partial set with different operational
        // limits. Only controls from the actual judgments can establish a match.
        let plans = if let Some(set) = view.grade_set {
            self.db
                .prepare(
                    "SELECT DISTINCT g.plan FROM revised_grades r
                JOIN stage_attempts a ON a.id=r.judge JOIN stage_grants g ON g.id=a.grant_id
                WHERE r.grade_set=?1 AND a.state='completed'",
                )?
                .query_map([set.to_string()], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            vec![view.plan.to_string()]
        };
        let mut controls = None;
        for id in plans {
            let review = self.review(id.parse().map_err(|_| store::Error::Corrupt)?)?;
            let actual = Controls::freeze(&review, &view.draft)?;
            if review.grading_policy()? != view.grading_policy
                || review.comparison.as_ref() != Some(&actual)
                || controls.as_ref().is_some_and(|prior| prior != &actual)
            {
                return Ok(None);
            }
            controls = Some(actual);
        }
        Ok(controls)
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
        let mut result = compare(
            &a,
            &b,
            self.comparison_controls(&a)?.as_ref(),
            self.comparison_controls(&b)?.as_ref(),
        )?;
        if run != baseline
            && let Some(schedule) = self.comparison_schedule(run)?
            && schedule.planned.iter().any(|s| s.run == baseline)
        {
            result.collection = "planned";
            result.group = Some(schedule.group);
        }
        Ok(result)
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
        Observation::Value(f) => Some(f.exact()),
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

#[derive(Serialize)]
pub struct Schedule {
    pub group: Digest,
    pub seed: Digest,
    pub algorithm: String,
    pub planned: Vec<Slot>,
    pub dispatched: Vec<ActivityId>,
}

#[derive(Serialize)]
pub struct Slot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requested_seed: Option<Digest>,
    pub run: ActivityId,
    pub trial: ActivityId,
    pub case: String,
    pub repetition: usize,
}

impl Store {
    pub fn comparison_schedule(&self, run: ActivityId) -> Result<Option<Schedule>> {
        use rusqlite::OptionalExtension;
        if self.schema()? < 21 {
            return Ok(None);
        }
        let group:Option<(String,String,String)>=self.db.query_row(
            "SELECT request_id,seed,algorithm FROM comparison_groups JOIN launch_runs USING(request_id)
             WHERE run_id=?1",[run.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let Some((key, seed, algorithm)) = group else {
            return Ok(None);
        };
        let seed = seed.parse().map_err(|_| store::Error::Corrupt)?;
        let mut planned = vec![];
        let mut stmt = self.db.prepare(
            "SELECT run_id,trial,case_id,repetition FROM launch_slots
            JOIN trial_bindings USING(trial) WHERE request_id=?1 ORDER BY position",
        )?;
        let mut rows = stmt.query([&key])?;
        while let Some(r) = rows.next()? {
            let trial = r
                .get::<_, String>(1)?
                .parse()
                .map_err(|_| store::Error::Corrupt)?;
            planned.push(Slot {
                requested_seed: (algorithm == crate::calibration::ORDER)
                    .then(|| crate::calibration::sample_seed(seed, trial)),
                run: r
                    .get::<_, String>(0)?
                    .parse()
                    .map_err(|_| store::Error::Corrupt)?,
                trial,
                case: r.get(2)?,
                repetition: usize::try_from(r.get::<_, i64>(3)?)
                    .map_err(|_| store::Error::Corrupt)?,
            });
        }
        let dispatched = self
            .db
            .prepare(
                "SELECT trial FROM dispatch_log d JOIN launch_slots s USING(trial)
            WHERE s.request_id=?1 ORDER BY d.position",
            )?
            .query_map([&key], |r| r.get::<_, String>(0))?
            .map(|row| row?.parse().map_err(|_| store::Error::Corrupt))
            .collect::<store::Result<Vec<_>>>()?;
        Ok(Some(Schedule {
            group: key.parse().map_err(|_| store::Error::Corrupt)?,
            seed,
            algorithm,
            planned,
            dispatched,
        }))
    }
}

#[cfg(test)]
mod tests;
