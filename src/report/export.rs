//! The public wire format has no place for answer bodies, verifier inputs or grade quotes.
use super::{Problem, Result, inert};
use crate::{
    compare::Controls,
    draft::Label,
    evidence::{Audience, State},
    identity::{ActivityId, Digest},
    metrics::*,
    run::TestView,
    store::{self, Store},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub format: String,
    pub schema: u32,
    pub source: Source,
    pub selection: Selection,
    pub status: Option<String>,
    pub tests: Option<Coverage>,
    pub trials: Option<Coverage>,
    pub controls: Option<Controls>,
    pub fingerprint: Option<Digest>,
    pub cases: Vec<Case>,
    pub reported: Vec<Measurement>,
    /// Number of decimal places, nearest with ties away from zero. Absent means exact.
    pub rounding: BTreeMap<String, u8>,
    pub omissions: Vec<String>,
    pub limitations: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub adapter: String,
    pub name: String,
    pub version: Option<String>,
    pub run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retries: Option<usize>,
    pub parent: Option<String>,
    pub started: Option<i64>,
    pub revision: Option<String>,
    pub suite: Option<Digest>,
    pub skill: Option<Digest>,
    pub observed_use: Option<String>,
    pub app_version: Option<String>,
    pub simulated: Option<bool>,
    pub grade_set: Option<String>,
    pub grading_policy: Option<Digest>,
}

#[derive(Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub label: Option<Label>,
    pub selected: Option<usize>,
    pub total: Option<usize>,
    pub filters: BTreeMap<String, String>,
    pub excluded: BTreeMap<String, String>,
    pub repetitions: Option<usize>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: Option<String>,
    pub revision: Option<String>,
    pub trials: Vec<Trial>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trial {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub annotations: BTreeMap<String, String>,
    pub id: Option<String>,
    pub repetition: Option<usize>,
    pub attempts: Vec<Attempt>,
    pub failure: Option<String>,
    pub measurements: Vec<Measurement>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub id: Option<String>,
    pub stage: String,
    pub state: String,
    pub failure: Option<String>,
    pub answer: Option<State>,
    pub capture: Option<State>,
    pub verification: Option<State>,
}

fn points(value: Option<Fraction>, coverage: Coverage, missing: &str) -> Measurement {
    Measurement {
        measure: Measure {
            name: "Score".into(),
            unit: Some("points out of 10".into()),
            rule: Some(Rule {
                direction: Direction::Higher,
                denominator: "scored cases".into(),
                aggregation: Aggregation::EqualCaseMean,
                missing: MissingRule::Exclude,
                coverage: CoverageRule::Complete,
            }),
        },
        observation: value.map_or_else(|| Observation::Missing(missing.into()), Observation::Value),
        coverage: Some(coverage),
        sample_count: Some(coverage.observed() as u64),
    }
}

impl Store {
    pub fn public_report(&self, id: ActivityId, set: Option<Digest>) -> Result<Document> {
        let _snapshot = self.read_snapshot()?;
        match self.imported_set(id, set)? {
            Some(saved) => Ok(saved.document),
            None => self.local_report(id, set),
        }
    }

    pub fn has_trial_records(&self, id: ActivityId) -> Result<bool> {
        Ok(self.schema()? >= 13
            && self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM current_runs WHERE run_id=?1)",
                [id.to_string()],
                |r| r.get(0),
            )?)
    }

    pub(crate) fn local_report(&self, id: ActivityId, set: Option<Digest>) -> Result<Document> {
        let record = self.get(id)?;
        let run = record.run;
        let mut doc = Document {
            format: "mdbench_report".into(),
            schema: 1,
            source: Source {
                adapter: "mdbench/v1".into(),
                name: run.title,
                version: Some(run.version),
                run: Some(id.to_string()),
                parent: run.parent.map(|v| v.to_string()),
                started: Some(run.started),
                suite: Some(run.suite),
                skill: run.skill,
                simulated: Some(run.simulated),
                ..Source::default()
            },
            status: None,
            tests: None,
            trials: None,
            selection: Selection::default(),
            controls: None,
            fingerprint: None,
            cases: vec![],
            reported: record.measurements,
            rounding: BTreeMap::new(),
            omissions: vec![
                "Skill text, answers, private checks, grading quotes and execution files withheld.".into(),
            ],
            limitations: vec![
                "A public report cannot rerun or regrade work. Comparisons need matching controls and reconciled coverage.".into(),
            ],
        };
        if run.simulated {
            doc.limitations.push(
                "Simulated results use local recordings. Model performance is unmeasured.".into(),
            );
        }
        if !self.has_trial_records(id)? {
            if set.is_some() {
                return Err(Problem::invalid(
                    "grade_set",
                    "No grade sets are available for this record.",
                ));
            }
            doc.omissions.push(format!(
                "No trial records or comparison controls for {} planned trials.",
                run.trials
            ));
            return Ok(doc);
        }
        let view = self.inspect_set(id, None, set)?;
        let review = self.review(view.plan)?;
        let candidate = &review.candidate;
        let setup = view.draft.setup();
        let mut filters = BTreeMap::from([("selection".into(), candidate.selection().to_string())]);
        if let Some(split) = &setup.split {
            filters.insert("split".into(), split.clone());
        }
        if let Some(seed) = setup.seed {
            filters.insert("seed".into(), seed.to_string());
        }
        if !setup.behaviors.is_empty() {
            filters.insert(
                "behaviors".into(),
                serde_json::json!(setup.behaviors).to_string(),
            );
        }
        doc.selection = Selection {
            label: Some(candidate.label()),
            selected: Some(view.cases.len()),
            total: Some(candidate.source().total),
            filters,
            repetitions: Some(candidate.repetitions()),
            ..Selection::default()
        };
        doc.controls = self.comparison_controls(&view)?;
        doc.fingerprint = doc
            .controls
            .as_ref()
            .map(Controls::fingerprint)
            .transpose()?
            .flatten();
        if doc.fingerprint.is_none() {
            doc.limitations
                .push("Incomplete controls prevent comparison.".into());
        }
        doc.source.revision = Some(candidate.source().revision.to_string());
        doc.source.grade_set = Some(set.map_or_else(|| "original".into(), |v| v.to_string()));
        doc.source.grading_policy = Some(view.grading_policy);
        doc.tests = Some(view.tests);
        doc.trials = Some(view.trials);
        let rubric = view.policy == Policy::TenPoint;
        if rubric {
            let mean = TestView::scores(&view.cases).average;
            let exact = mean.as_ref().and_then(Fraction::compact);
            if mean.is_some() && exact.is_none() {
                doc.omissions
                    .push("Exact mean exceeds the portable fraction range.".into());
            }
            doc.reported
                .push(points(exact, view.trials, "Mean unavailable"));
        }
        doc.status = Some(view.status);
        doc.source.observed_use = Some(view.provenance.observed_use);
        doc.source.app_version = view.provenance.app_version;
        for case in view.cases {
            let member = candidate
                .members()
                .iter()
                .find(|m| m.id == case.id)
                .ok_or(store::Error::Corrupt)?;
            let mut trials = vec![];
            for trial in case.trials {
                let mut attempts = vec![];
                for a in trial.attempts {
                    let mut answer = a.answer_saved.then_some(State::Withheld);
                    let mut capture = None;
                    let mut verification = None;
                    if let Some(outcome) = a.outcome {
                        let public = self
                            .view_artifact(outcome.scope, outcome.answer, Audience::Public, 0)
                            .map_err(|_| store::Error::Corrupt)?;
                        answer = Some(public.state);
                        capture = Some(outcome.capture);
                        verification = outcome.observation;
                    }
                    attempts.push(Attempt {
                        id: Some(a.job.to_string()),
                        stage: "execution".into(),
                        state: a.state,
                        failure: None,
                        answer,
                        capture,
                        verification,
                    });
                }
                attempts.extend(trial.judging.into_iter().map(|a| Attempt {
                    id: Some(a.job.to_string()),
                    stage: "judging".into(),
                    state: a.state,
                    failure: a.reason.map(String::from),
                    answer: None,
                    capture: None,
                    verification: None,
                }));
                let mut measurements = vec![];
                if rubric {
                    measurements.push(points(
                        trial.score.and_then(|v| Fraction::new(v.into(), 1)),
                        Coverage::new(usize::from(trial.score.is_some()), 1).unwrap(),
                        trial.reason.unwrap_or("Unavailable"),
                    ));
                }
                trials.push(Trial {
                    annotations: BTreeMap::new(),
                    id: Some(trial.trial.to_string()),
                    repetition: Some(trial.repetition),
                    attempts,
                    failure: trial.reason.map(String::from),
                    measurements,
                });
            }
            doc.cases.push(Case {
                id: Some(case.id),
                revision: Some(member.revision.to_string()),
                trials,
            });
        }
        Ok(doc)
    }
}

fn metric(m: &Measurement) -> String {
    let value = match &m.observation {
        Observation::Value(v) if v.denominator.get() == 1 => v.numerator.to_string(),
        Observation::Value(v) => format!("{}/{}", v.numerator, v.denominator),
        Observation::Missing(reason) => format!("— {}", inert(reason)),
    };
    format!(
        "{}  {value}  {}",
        inert(&m.measure.name),
        inert(m.measure.unit.as_deref().unwrap_or("unit unknown"))
    )
}

impl Document {
    pub fn markdown(&self) -> String {
        // Indented blocks keep imported names and punctuation inert in Markdown.
        let mut out = String::from("# mdBench report\n\n");
        let label = match self.source.simulated {
            Some(true) => "Simulated",
            Some(false) => "Reported",
            None => "Simulation status unknown",
        };
        let number = |n: Option<usize>| n.map_or_else(|| "?".into(), |v| v.to_string());
        writeln!(
            out,
            "    {label} · {} · {}/{} selected",
            inert(&self.source.name),
            number(self.selection.selected),
            number(self.selection.total)
        )
        .unwrap();
        if let Some(n) = self.source.retries {
            writeln!(out, "    Job retries  {n}").unwrap();
        }
        for (kind, coverage) in [("Tests", self.tests), ("Trials", self.trials)] {
            if let Some(c) = coverage {
                writeln!(out, "    {kind}  {} of {}", c.observed(), c.planned()).unwrap();
            }
        }
        out.push_str("\n## Reported metrics\n\n");
        for m in &self.reported {
            writeln!(
                out,
                "    {}\n        {}",
                metric(m),
                serde_json::json!(m.measure.rule)
            )
            .unwrap();
        }
        out.push_str("\n## Tests\n\n");
        for c in &self.cases {
            writeln!(
                out,
                "    {}",
                inert(c.id.as_deref().unwrap_or("Unknown case"))
            )
            .unwrap();
            for t in &c.trials {
                writeln!(
                    out,
                    "      Trial {}  {}",
                    inert(t.id.as_deref().unwrap_or("unknown")),
                    inert(t.failure.as_deref().unwrap_or(""))
                )
                .unwrap();
                for (k, v) in &t.annotations {
                    writeln!(out, "        {}  {}", inert(k), inert(v)).unwrap();
                }
                for m in &t.measurements {
                    writeln!(out, "        {}", metric(m)).unwrap();
                }
                for a in &t.attempts {
                    writeln!(
                        out,
                        "        {} {}  {}",
                        inert(&a.stage),
                        inert(&a.state),
                        inert(a.failure.as_deref().unwrap_or(""))
                    )
                    .unwrap();
                    for state in [a.answer, a.capture, a.verification]
                        .into_iter()
                        .flatten()
                        .filter(|s| *s != State::Complete)
                    {
                        writeln!(out, "          {state:?}").unwrap();
                    }
                }
            }
        }
        out.push_str("\n## Limitations and omissions\n\n");
        for note in self.limitations.iter().chain(&self.omissions) {
            writeln!(out, "    {}", inert(note)).unwrap();
        }
        out.push_str("\n## Provenance and comparison controls\n\n");
        for data in [
            serde_json::json!(self.source),
            serde_json::json!(self.selection),
            serde_json::json!(self.controls),
            serde_json::json!(self.fingerprint),
        ] {
            for line in format!("{data:#}").lines() {
                writeln!(out, "    {line}").unwrap();
            }
        }
        out
    }
}
