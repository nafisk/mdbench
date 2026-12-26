//! Separate profiles for the published SkillsBench selections and pinned raw result schema.
use super::{external::*, *};
use crate::report::export::Case;
use serde::Deserialize;
use serde_json::value::RawValue;

type Numeric = Box<RawValue>;

fn add(doc: &mut Document, id: String, trial: Trial) -> Result<()> {
    if id.trim().is_empty() {
        return Err(invalid());
    }
    if id == "offer-letter-generator" && !doc.cases.iter().any(|c| c.id.as_ref() == Some(&id)) {
        doc.limitations
            .push("Offer letter requires a DOCX deliverable. Text-only replay unavailable.".into());
    }
    if let Some(case) = doc.cases.iter_mut().find(|c| c.id.as_ref() == Some(&id)) {
        case.trials.push(trial);
    } else {
        doc.cases.push(Case {
            id: Some(id),
            revision: None,
            trials: vec![trial],
        });
    }
    Ok(())
}

fn reward(v: &RawValue) -> Result<Measurement> {
    let n = number(v)?;
    if n.numerator < 0 || n.numerator as u64 > n.denominator.get() {
        return Err(invalid());
    }
    Ok(Measurement {
        measure: Measure {
            name: "reward".into(),
            unit: Some("ratio".into()),
            rule: Some(Rule {
                direction: Direction::Higher,
                denominator: "scored trials".into(),
                aggregation: Aggregation::Mean,
                missing: MissingRule::Exclude,
                coverage: CoverageRule::Observed,
            }),
        },
        observation: Observation::Value(n),
        sample_count: Some(1),
        coverage: Coverage::new(1, 1),
    })
}

#[derive(Deserialize)]
struct Row {
    dataset: String,
    version: String,
    agent_group: String,
    run_ts: Option<String>,
    model: String,
    mode: String,
    task: String,
    trial_id: Option<String>,
    reward: Option<Numeric>,
    passed: Option<bool>,
    timeout: bool,
    fail_mode: Option<String>,
    audit_action: Option<String>,
    audit_category: Option<String>,
    audit_verdict: Option<String>,
    tokens: Option<Numeric>,
    timing_total_s: Option<Numeric>,
}

pub fn selected(text: &str) -> Result<Inspection> {
    if text.len() > input::FILE_LIMIT {
        return Err(invalid());
    }
    let mut d = document("benchflow-selected-v1.1", "SkillsBench");
    d.source.version = Some("v1.1".into());
    for line in text.lines().filter(|s| !s.trim().is_empty()) {
        let row: Row = parse(line)?;
        if row.dataset != "skillsbench" || row.version != "v1.1" {
            return Err(invalid());
        }
        let info = BTreeMap::from([
            ("agent_group".into(), row.agent_group),
            ("model".into(), row.model),
            ("mode".into(), row.mode),
        ]);
        if !d.cases.is_empty() && (d.source.run != row.run_ts || d.selection.filters != info) {
            return Err(invalid());
        }
        d.source.run = row.run_ts;
        d.selection.filters = info;
        let mut measures = vec![];
        if let Some(v) = row.reward.as_deref() {
            measures.push(reward(v)?);
        }
        for (name, unit, v) in [
            ("tokens", "tokens", row.tokens),
            ("timing_total_s", "s", row.timing_total_s),
        ] {
            if let Some(raw) = v {
                measures.push(value(name, Some(unit), &raw)?);
            }
        }
        let failure = if row.timeout {
            Some("timeout".into())
        } else if row.reward.is_none()
            || row
                .fail_mode
                .as_deref()
                .is_some_and(|s| s.contains("verifier") || s.contains("error"))
        {
            Some(
                row.fail_mode
                    .clone()
                    .unwrap_or_else(|| "reward unavailable".into()),
            )
        } else {
            None
        };
        let annotations = [
            ("audit_action", row.audit_action),
            ("audit_category", row.audit_category),
            ("audit_verdict", row.audit_verdict),
            ("fail_mode", row.fail_mode),
            ("passed", row.passed.map(|v| v.to_string())),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| (k.to_string(), v)))
        .collect();
        add(
            &mut d,
            row.task,
            Trial {
                id: row.trial_id,
                repetition: None,
                annotations,
                attempts: vec![],
                failure,
                measurements: measures,
            },
        )?;
    }
    d.omissions.push("Selected rows only. Retries, task revisions, board totals, overlays and unrecognized fields unavailable.".into());
    finish(d)
}

#[derive(Deserialize)]
struct Raw {
    task_name: String,
    rollout_name: Option<String>,
    agent: String,
    model: String,
    skill_mode: String,
    rewards: BTreeMap<String, Numeric>,
    error: Option<Numeric>,
    verifier_error: Option<Numeric>,
    verifier_timeout_info: Option<Numeric>,
    idle_timeout_info: Option<Numeric>,
    error_category: Option<String>,
    verifier_error_category: Option<String>,
    timing: Option<BTreeMap<String, Numeric>>,
    agent_result: Option<BTreeMap<String, Numeric>>,
    final_metrics: Option<BTreeMap<String, Numeric>>,
    #[serde(default)]
    schema_version: Option<Numeric>,
}

pub fn trial(text: &str) -> Result<Inspection> {
    let row: Raw = parse(text)?;
    if row.schema_version.is_some() || !row.rewards.contains_key("reward") {
        return Err(invalid());
    }
    let mut d = document("benchflow-c40f5ef8", "BenchFlow");
    d.selection.filters = BTreeMap::from([
        ("agent".into(), row.agent),
        ("model".into(), row.model),
        ("skill_mode".into(), row.skill_mode),
    ]);
    let mut measures = vec![];
    for (name, v) in row.rewards {
        measures.push(if name == "reward" {
            reward(&v)?
        } else {
            value(&name, None, &v)?
        });
    }
    for (fields, field, unit) in [
        (row.timing, "total", "s"),
        (row.agent_result, "total_tokens", "tokens"),
        (row.final_metrics, "total_cost_usd", "USD"),
    ] {
        if let Some(v) = fields
            .as_ref()
            .and_then(|f| f.get(field))
            .filter(|v| v.get() != "null")
        {
            measures.push(value(field, Some(unit), v)?);
        }
    }
    let mut errors = vec![];
    if let Some(e) = row.error_category {
        errors.push(e);
    } else if row.idle_timeout_info.is_some() {
        errors.push("timeout".into());
    } else if row.error.is_some() {
        errors.push("execution error".into());
    }
    if let Some(e) = row.verifier_error_category {
        errors.push(format!("verifier {e}"));
    } else if row.verifier_timeout_info.is_some() {
        errors.push("verifier timeout".into());
    } else if row.verifier_error.is_some() {
        errors.push("verifier error".into());
    }
    let failure = (!errors.is_empty()).then(|| errors.join(", "));
    add(
        &mut d,
        row.task_name,
        Trial {
            id: row.rollout_name,
            repetition: None,
            annotations: BTreeMap::new(),
            failure,
            attempts: vec![],
            measurements: measures,
        },
    )?;
    d.omissions.push("Single trial. No assumed job ID, version, revision, retries or totals. Additional telemetry and unrecognized fields omitted.".into());
    finish(d)
}
