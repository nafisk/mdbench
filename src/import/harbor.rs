//! Harbor v1 job and trial summaries. Never resolve references in the supplied data.
use super::{external::*, *};
use crate::report::export::Case;
use serde::Deserialize;
use serde_json::value::RawValue;

fn legacy() -> u8 {
    1
}

#[derive(Deserialize)]
struct Job {
    #[serde(default = "legacy")]
    schema_version: u8,
    id: Option<String>,
    n_total_trials: usize,
    stats: Stats,
}
#[derive(Deserialize)]
struct Stats {
    n_completed_trials: usize,
    n_errored_trials: Option<usize>,
    n_retries: Option<usize>,
    evals: BTreeMap<String, Group>,
}
type Numbers = BTreeMap<String, Box<RawValue>>;
#[derive(Deserialize)]
struct Group {
    n_trials: usize,
    #[serde(default)]
    metrics: Vec<Numbers>,
    pass_at_k: Option<Numbers>,
}
#[derive(Deserialize)]
struct Config {
    job_id: Option<String>,
}
#[derive(Deserialize)]
struct Verification {
    rewards: Option<Numbers>,
}
#[derive(Deserialize)]
struct Exception {
    exception_type: String,
}
#[derive(Deserialize)]
struct Step {
    exception_info: Option<Exception>,
}
#[derive(Deserialize)]
struct Row {
    #[serde(default = "legacy")]
    schema_version: u8,
    id: Option<String>,
    task_name: Option<String>,
    task_checksum: Option<String>,
    trial_name: Option<String>,
    config: Config,
    verifier_result: Option<Verification>,
    reward_valid: Option<bool>,
    exception_info: Option<Exception>,
    step_results: Option<Vec<Step>>,
}

fn project(row: Row) -> Result<Trial> {
    let mut annotations = BTreeMap::new();
    if let Some(name) = row.trial_name {
        annotations.insert("trial_name".into(), name);
    }
    let errors = row
        .exception_info
        .into_iter()
        .chain(
            row.step_results
                .into_iter()
                .flatten()
                .filter_map(|s| s.exception_info),
        )
        .map(|e| e.exception_type)
        .collect::<Vec<_>>()
        .join(", ");
    let mut measurements = vec![];
    let mut unsupported = false;
    for (name, v) in row
        .verifier_result
        .and_then(|v| v.rewards)
        .unwrap_or_default()
    {
        if matches!(v.get().as_bytes().first(), Some(b'-' | b'0'..=b'9')) {
            measurements.push(value(&name, None, &v)?);
        } else {
            unsupported = true;
        }
    }
    let failure = if !errors.is_empty() && row.reward_valid != Some(true) {
        Some(errors)
    } else {
        if !errors.is_empty() {
            annotations.insert("exceptions".into(), errors);
        }
        if row.reward_valid == Some(false) {
            Some("Invalid reward".into())
        } else if measurements.is_empty() && !unsupported {
            Some("Reward unavailable".into())
        } else {
            None
        }
    };
    if unsupported {
        annotations.insert(
            "unsupported_rewards".into(),
            "Nonnumeric rewards omitted".into(),
        );
    }
    Ok(Trial {
        id: row.id,
        repetition: None,
        attempts: vec![],
        failure,
        annotations,
        measurements,
    })
}

pub fn read(root: &input::Root) -> Result<Inspection> {
    let job_text = root.read("result.json", input::FILE_LIMIT)?;
    let job: Job = parse(&job_text)?;
    if job.schema_version != 1 || job.stats.evals.len() != 1 {
        return Err(invalid());
    }
    let mut d = document("harbor-v1", "Harbor");
    d.source.version = Some("1".into());
    d.source.retries = job.stats.n_retries;
    d.source.run = job.id;
    let (name, group) = job.stats.evals.into_iter().next().ok_or_else(invalid)?;
    d.selection.filters.insert("evaluation".into(), name);
    d.limitations.push(format!(
        "Reported job totals · {} planned · {} completed · {} errored · {} in evaluation.",
        job.n_total_trials,
        job.stats.n_completed_trials,
        job.stats
            .n_errored_trials
            .map_or_else(|| "unknown".into(), |n| n.to_string()),
        group.n_trials
    ));
    for (key, n) in group.metrics.into_iter().flatten() {
        d.reported.push(value(&key, None, &n)?);
    }
    for (k, n) in group.pass_at_k.unwrap_or_default() {
        d.reported.push(value(&format!("pass_at_k.{k}"), None, &n)?);
    }
    let mut remaining = input::FILE_LIMIT - job_text.len();
    let mut count = 0;
    for dir in root
        .matches(".", "")?
        .into_iter()
        .filter(|s| s.ends_with('/'))
    {
        let text = root.read(&format!("{dir}result.json"), remaining)?;
        remaining -= text.len();
        let mut row: Row = parse(&text)?;
        if row.schema_version != 1 {
            return Err(invalid());
        }
        match (&d.source.run, &row.config.job_id) {
            (Some(job), Some(other)) if job != other => return Err(invalid()),
            (Some(_), Some(_)) => {}
            _ => {
                d.selection
                    .filters
                    .insert("job_membership".into(), "unknown".into());
            }
        }
        let id = row.task_name.take();
        let revision = row.task_checksum.take();
        let trial = project(row)?;
        if let Some(case) = d.cases.iter_mut().find(|c| id.is_some() && c.id == id) {
            if case.revision != revision {
                return Err(invalid());
            }
            case.trials.push(trial);
        } else {
            d.cases.push(Case {
                id,
                revision,
                trials: vec![trial],
            });
        }
        count += 1;
    }
    if count != job.n_total_trials || count != group.n_trials {
        d.limitations.push(format!(
            "Only {count} supplied trial records. Counts disagree with the job or evaluation."
        ));
    }
    d.cases.sort_by(|a, b| a.id.cmp(&b.id));
    for case in &mut d.cases {
        case.trials.sort_by(|a, b| a.id.cmp(&b.id));
    }
    d.omissions.push("Job retries have no per-trial mapping. Reward buckets, logs, paths, configs and unrecognized fields omitted. Metric preferences and denominators unknown.".into());
    finish(d)
}
