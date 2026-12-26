use super::*;
use crate::{
    report::{self, Status},
    run::{Launch, Receipt, recovery::Recovery},
};
use serde_json::Value;

pub(super) fn run(args: &[&str]) -> Result<Report> {
    let [plan, flags @ ..] = args else {
        return Err(usage());
    };
    let mut options = std::collections::BTreeMap::new();
    for pair in flags.chunks(2) {
        let [flag, value] = pair else {
            return Err(usage());
        };
        if !matches!(*flag, "--grant" | "--request" | "--approve")
            || options.insert(*flag, *value).is_some()
        {
            return Err(usage());
        }
    }
    let arg = |name: &str| options.get(name).copied().ok_or_else(usage);
    let mut db = history()?;
    let id: Digest = plan.parse().map_err(|_| usage())?;
    let approval: Digest = arg("--approve")?.parse().map_err(|_| usage())?;
    let key = arg("--request")?;
    if id != approval {
        return Err(Problem::invalid(
            "approval",
            "Approve the exact reviewed plan ID.",
        ));
    }
    if db.recovery_target(id)?.is_some() {
        if options.contains_key("--grant") {
            return Err(usage());
        }
        let receipt = db.run_author_recovery(id, key)?;
        let mut report = receipt_report(&db, receipt, true)?;
        report.ids["plan"] = json!(id);
        report.data["operation"] = json!("reconcile_draft");
        return Ok(report);
    }
    let operation = db.recovery_plan(id)?;
    if matches!(operation, Some((true, _))) {
        if options.contains_key("--grant") {
            return Err(usage());
        }
        return receipt_report(&db, db.check_receipts(id, key)?, true);
    }
    let launch = Launch {
        plan: operation.as_ref().map_or(id, |(_, view)| view.plan),
        approval,
        grant: arg("--grant")?.parse().map_err(|_| usage())?,
        key,
    };
    let signals =
        Interrupts::listen().map_err(|_| Problem::failed("Cannot register interrupt handler."))?;
    let receipt = match operation {
        Some((false, view)) => db.continue_run(view.run, &launch, &signals.flag),
        _ if db.author_plan(id)?.is_some() => db.run_author(&launch, &signals.flag),
        _ => db.launch_until(&launch, &signals.flag),
    }?;
    drop(signals);
    receipt_report(&db, receipt, true)
}

pub(super) fn stop(key: &str) -> Result<Report> {
    let db = history()?;
    db.db.busy_timeout(std::time::Duration::from_secs(5))?;
    receipt_report(&db, db.stop(key)?, false)
}

pub(super) fn request(key: &str) -> Result<Report> {
    let db = history()?;
    receipt_report(&db, db.lookup(key)?, false)
}

fn receipt_report(db: &Store, receipt: Receipt, replay_status: bool) -> Result<Report> {
    let _snapshot = db.db.unchecked_transaction()?;
    let receipt = db.receipt(receipt.request)?;
    if let Some(plan) = db.author_plan(receipt.plan)? {
        return Ok(authoring::receipt(plan, receipt, replay_status));
    }
    if let Some(view) = db.delivery_report(receipt.request)? {
        let mut report = recovery_report(None, true, &view)?;
        report.ids["request"] = json!(receipt.request);
        report.data["receipt"] = json!(receipt);
        return Ok(report);
    }
    let mut text = format!("Simulation · {}", receipt.status);
    let mut results = vec![];
    let selected = db.review(receipt.plan)?.regrade.map(|r| r.id);
    if let Some(set) = selected {
        write!(text, "\nGrade set {set}").unwrap();
    }
    for id in &receipt.runs {
        let view = db.inspect_set(*id, None, selected)?;
        write!(text, "\nRun {}  {id}\n{}", view.number, summary(&view)).unwrap();
        results.push(view);
    }
    let ids = json!({"grade_set":selected,"plan":receipt.plan,"request":receipt.request,"runs":receipt.runs});
    let schedule = if receipt.runs.len() > 1 {
        db.comparison_schedule(receipt.runs[0])?
    } else {
        None
    };
    let mut response = Report::complete(
        ids,
        json!({"receipt":receipt,"results":results,"simulated":true,"schedule":schedule}),
        text,
    );
    if replay_status {
        response.status = receipt.exit();
        if !matches!(response.status, Status::Complete) {
            response.errors.push(Problem {
                code: "incomplete",
                message: receipt
                    .reason
                    .unwrap_or_else(|| "Inspect the existing request for progress.".into()),
                status: response.status,
            });
        }
    }
    Ok(response)
}

pub(super) fn list() -> Result<Report> {
    let db = history()?;
    let mut text = String::new();
    let mut items = vec![];
    for entry in db.history()? {
        let Ok(row) = entry else {
            items.push(json!({"unavailable":true}));
            writeln!(text, "Unavailable history entry").unwrap();
            continue;
        };
        if row.imported {
            let source = db.imported(row.id);
            let Ok(Some(saved)) = source else {
                items.push(json!({"unavailable":true,"number":row.number}));
                writeln!(text, "{}  Unavailable imported report", row.number).unwrap();
                continue;
            };
            let simulated = saved.document.source.simulated;
            let mode = match simulated {
                Some(true) => "simulated",
                Some(false) => "reported",
                None => "unknown",
            };
            writeln!(
                text,
                "{}  {}  {}  {mode}",
                row.number,
                row.id,
                inert(&row.title)
            )
            .unwrap();
            items.push(
                json!({"id":row.id,"number":row.number,"title":row.title,"started":row.started,
                "trials":row.trials,"status":"imported","simulated":simulated}),
            );
            continue;
        }
        let status:Option<String>=db.db.query_row(
            "SELECT status FROM current_runs JOIN request_state ON request_state.id=request_id WHERE run_id=?1",
            [row.id.to_string()],|r|r.get(0)).optional()?;
        writeln!(
            text,
            "{}  {}  {}  {}",
            row.number,
            row.id,
            inert(&row.title),
            status.as_deref().unwrap_or("saved")
        )
        .unwrap();
        items.push(json!({"id":row.id,"number":row.number,"title":row.title,"started":row.started,
            "trials":row.trials,"status":status,"simulated":db.get(row.id).ok().map(|r|r.run.simulated)}));
    }
    if items.is_empty() {
        text.push_str("No saved runs.");
    }
    Ok(Report::complete(
        json!({}),
        json!({"runs":items}),
        text.trim_end().into(),
    ))
}

use rusqlite::OptionalExtension;
fn summary(view: &crate::run::RunView) -> String {
    if view.policy != crate::metrics::Policy::TenPoint {
        return format!(
            "Native results  {}",
            inert(&json!(view.measurements).to_string())
        );
    }
    let mut body = String::new();
    for (i, case) in view.cases.iter().enumerate() {
        writeln!(
            body,
            "{:02}  {:>4}  {}",
            i + 1,
            case.average.as_deref().unwrap_or("—"),
            inert(&case.title)
        )
        .unwrap();
    }
    write!(
        body,
        "Average {} / 10 · {} of {} tests · {} of {} trials",
        view.average.as_deref().unwrap_or("—"),
        view.tests.observed(),
        view.tests.planned(),
        view.trials.observed(),
        view.trials.planned()
    )
    .unwrap();
    body
}

pub(super) fn show(args: &[&str]) -> Result<Report> {
    let [name, flags @ ..] = args else {
        return Err(usage());
    };
    let index = |s: &str| draft::count(s).map_err(select_error);
    let (set, flags) = match flags {
        ["--grade-set", "original", rest @ ..] => (None, rest),
        ["--grade-set", id, rest @ ..] => (Some(id.parse().map_err(|_| usage())?), rest),
        _ => (None, flags),
    };
    let focus = match flags {
        [] => None,
        ["--case", n] => Some((index(n)?, 1)),
        ["--case", n, "--trial", r] => Some((index(n)?, index(r)?)),
        _ => return Err(usage()),
    };
    let db = history()?;
    let id = db.resolve_run(name)?;
    if let Some(saved) = db.imported(id)? {
        if set.is_some() {
            return Err(Problem::invalid(
                "grade_set",
                "Only the imported grades are available.",
            ));
        }
        let selected = if let Some((n, r)) = focus {
            Some(
                saved
                    .document
                    .cases
                    .get(n - 1)
                    .and_then(|case| case.trials.get(r - 1))
                    .ok_or_else(usage)?,
            )
        } else {
            None
        };
        let mut text = String::from("Imported · no replay or regrade\n");
        if let Some(trial) = selected {
            text.push_str(&serde_json::to_string_pretty(trial).map_err(|_| usage())?);
        } else {
            text.push_str(&saved.document.markdown());
        }
        for m in &saved.recomputed {
            write!(
                text,
                "\nRecomputed {}  {}",
                inert(&m.measure.name),
                json!(m.observation)
            )
            .unwrap();
        }
        for reason in &saved.reasons {
            write!(text, "\nNo comparison · {}", inert(reason)).unwrap();
        }
        return Ok(Report::complete(
            json!({"run":id}),
            json!({"report":saved,"trial":selected,"comparable":saved.comparable(),"replay":false,"regrade":false}),
            text,
        ));
    }
    let view = db.inspect_set(id, focus, set)?;
    let mut text = format!(
        "Simulation · run {} · {}\n{}",
        view.number,
        view.status,
        summary(&view)
    );
    text.push_str(if view.provenance.skill_available {
        if view.provenance.observed_use == "verified" {
            "\nSkill supplied · use verified"
        } else {
            "\nSkill supplied · use unknown"
        }
    } else {
        "\nWithout skill"
    });
    let sets: Vec<_> = db
        .grade_sets(id)?
        .into_iter()
        .map(|d| d.to_string())
        .collect();
    if let Some(set) = set {
        write!(text, "\nGrade set {set}").unwrap();
    } else if !sets.is_empty() {
        write!(
            text,
            "\nOriginal grades · available sets {}",
            sets.join(", ")
        )
        .unwrap();
    }
    if let Some((n, r)) = focus {
        let trial = &view.cases[n - 1].trials[r - 1];
        write!(
            text,
            "\nCase {n:02} · trial {r} · {} attempts",
            trial.attempts.len()
        )
        .unwrap();
        if let Some(reason) = trial.reason {
            write!(text, "\n{reason}").unwrap();
        }
        for attempt in &trial.attempts {
            if let Some(answer) = &attempt.output {
                write!(text, "\nOutput  {}", report::artifact(answer)).unwrap();
            }
            if let Some(grade) = attempt.outcome.as_ref().and_then(|o| o.grade.as_ref()) {
                for check in &grade.checks {
                    if let Some(rating) = &check.rating {
                        write!(
                            text,
                            "\n{}  {} points · {}\n  “{}”",
                            inert(&check.check),
                            check.points,
                            inert(&rating.reason),
                            inert(&rating.quote)
                        )
                        .unwrap();
                        if let Some(reason) = &check.explanation {
                            write!(text, "\n  {}", inert(reason)).unwrap();
                        }
                        continue;
                    }
                    write!(
                        text,
                        "\n{}  {} points · {} of {} matched{}",
                        inert(&check.check),
                        check.points,
                        check.matched,
                        check.examined,
                        if check.locked { " (locked)" } else { "" }
                    )
                    .unwrap();
                }
            }
        }
    }
    let notices = manage::lifecycle(&db, &view.draft)?;
    if !notices.is_empty() {
        write!(text, "\nNotices {}", json!(notices)).unwrap();
    }
    let mut data = serde_json::to_value(&view).map_err(|_| store::Error::Corrupt)?;
    data["notices"] = Value::Array(notices);
    data["grade_sets"] = json!(sets);
    if set.is_none() && view.status != "complete" {
        let progress = db.recovery(id)?;
        let amount = outstanding(&progress)?;
        write!(
            text,
            "\n{} outstanding · {} units reserved\n{}",
            progress.pending.len(),
            amount,
            progress.remedy()
        )
        .unwrap();
        data["pending"] = json!(progress.pending);
        data["reserved"] = json!(amount);
        data["remedy"] = json!(progress.remedy());
    }
    Ok(Report::complete(
        json!({"run":id,"plan":view.plan}),
        data,
        text,
    ))
}

fn outstanding(view: &Recovery) -> Result<u64> {
    view.pending.iter().try_fold(0u64, |total, item| {
        total
            .checked_add(item.maximum)
            .ok_or(store::Error::Corrupt.into())
    })
}

fn recovery_report(id: Option<Digest>, check: bool, view: &Recovery) -> Result<Report> {
    let amount = outstanding(view)?;
    let action = match (id, check) {
        (Some(_), true) => "Check saved receipts",
        (Some(_), false) => "Continue evaluation",
        _ => "Saved progress",
    };
    let grade = view
        .remaining
        .iter()
        .filter(|r| r.grade_only.is_some())
        .count();
    let mut text = format!(
        "{action} · {}\n{} to run · {grade} to grade · {} outstanding · {amount} units reserved",
        view.status,
        view.remaining.len() - grade,
        view.pending.len()
    );
    if let Some(id) = id {
        write!(text, "\nPlan {id}").unwrap();
        if check {
            text.push_str("\nLocal status check only. No dispatch.");
        } else {
            write!(text, "\nUse a valid grant for {}", view.plan).unwrap();
        }
    } else {
        write!(text, "\n{}", view.remedy()).unwrap();
    }
    for item in &view.pending {
        write!(
            text,
            "\nRequest {} · {} reserved",
            item.client_request, item.maximum
        )
        .unwrap();
    }
    Ok(Report::complete(
        json!({"plan":id,"run":view.run,"source_plan":view.plan}),
        json!({"progress":view,"action":action,"reserved":amount,"remedy":view.remedy(),"dispatched":false}),
        text,
    ))
}

pub(super) fn plan_recovery(name: &str, check: bool) -> Result<Report> {
    let db = history()?;
    let (id, view) = db.plan_recovery(db.resolve_run(name)?, check)?;
    recovery_report(Some(id), check, &view)
}

pub(super) fn review(id: &str) -> Result<Report> {
    let db = history()?;
    let id = id.parse().map_err(|_| usage())?;
    if db.author_plan(id)?.is_some() || db.recovery_target(id)?.is_some() {
        return authoring::review(&db, id, true);
    }
    if let Some((check, view)) = db.recovery_plan(id)? {
        let mut report = recovery_report(Some(id), check, &view)?;
        report.data["review"] = json!(db.review(view.plan)?);
        return Ok(report);
    }
    show_plan(&db, id, true, None)
}

pub(super) fn close(name: &str) -> Result<Report> {
    let db = history()?;
    let view = db.close_run(db.resolve_run(name)?)?;
    recovery_report(None, false, &view)
}

pub(super) fn compare(args: &[&str]) -> Result<Report> {
    let [name, flags @ ..] = args else {
        return Err(usage());
    };
    let mut options = BTreeMap::new();
    for pair in flags.chunks(2) {
        let [key, value] = pair else {
            return Err(usage());
        };
        if !matches!(*key, "--against" | "--grade-set" | "--against-grade-set")
            || options.insert(*key, *value).is_some()
        {
            return Err(usage());
        }
    }
    let select = |flag: &str| {
        options
            .get(flag)
            .filter(|s| **s != "original")
            .map(|s| s.parse().map_err(|_| usage()))
            .transpose()
    };
    let db = history()?;
    let run = db.resolve_run(name)?;
    let imported = db.is_import(run)?;
    let against =
        match options.get("--against") {
            None if imported => {
                return Err(Problem::invalid(
                    "baseline",
                    "Select a local baseline with --against RUN.",
                ));
            }
            Some(value) => db.resolve_run(value)?,
            None => db.get(run)?.run.parent.ok_or_else(|| {
                Problem::invalid("baseline", "Select a baseline with --against RUN.")
            })?,
        };
    if imported || db.is_import(against)? {
        let pair = db.compare_reports(
            run,
            against,
            select("--grade-set")?,
            select("--against-grade-set")?,
        )?;
        return Ok(Report::complete(
            json!({"run":run,"against":against}),
            json!(pair),
            pair.text(),
        ));
    }
    let result = db.compare(
        run,
        against,
        select("--grade-set")?,
        select("--against-grade-set")?,
    )?;
    let side = |s: &crate::compare::Side| {
        format!(
            "Run {} · {} · {}/{} tests · {}/{} trials",
            s.number,
            s.grade_set
                .map_or("original".to_string(), |g| g.to_string()),
            s.tests.observed(),
            s.tests.planned(),
            s.trials.observed(),
            s.trials.planned()
        )
    };
    let mut text = format!(
        "{} · {}\n{}\nAgainst {}",
        result.collection,
        result.observation,
        side(&result.candidate),
        side(&result.baseline)
    );
    if result.simulated {
        text.push_str("\nSimulation · recorded answers cannot establish skill impact.");
    }
    if !result.reasons.is_empty() {
        write!(text, "\nNo delta · {}", result.reasons.join(", ")).unwrap();
    }
    text.push_str("\n\n    Run   Base  Change");
    let score = |s: Option<&crate::compare::Stats>| {
        s.map_or("—".to_string(), |s| {
            let mut out = s.average.clone().unwrap_or_else(|| "—".into());
            if s.trials.planned() > 1
                && let Some((lo, hi)) = s.within_case
            {
                write!(out, " [{lo}–{hi}]").unwrap();
            }
            out
        })
    };
    let delta = |d: &Option<crate::compare::Change>| {
        d.as_ref().map_or("—".to_string(), |d| d.amount.clone())
    };
    for (i, row) in result.rows.iter().enumerate() {
        write!(
            text,
            "\n{:02}  {:>4}  {:>4}  {:>6}  {}",
            i + 1,
            score(row.candidate.as_ref()),
            score(row.baseline.as_ref()),
            delta(&row.delta),
            inert(&row.title)
        )
        .unwrap();
    }
    write!(
        text,
        "\nAverage  {} vs {}  {}",
        result.candidate.average.as_deref().unwrap_or("—"),
        result.baseline.average.as_deref().unwrap_or("—"),
        delta(&result.delta)
    )
    .unwrap();
    if let (Some((a, b)), Some((x, y))) = (
        &result.candidate.case_mean_range,
        &result.baseline.case_mean_range,
    ) {
        write!(text, "\nCase means  {a}–{b} vs {x}–{y}").unwrap();
    }
    Ok(Report::complete(
        json!({"run":run,"baseline":against,"grade_set":result.candidate.grade_set,
        "against_grade_set":result.baseline.grade_set}),
        json!(result),
        text,
    ))
}
