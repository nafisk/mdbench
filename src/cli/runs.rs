use super::*;
use crate::{
    report::{self, Status},
    run::{Launch, Receipt},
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
    let launch = Launch {
        plan: plan.parse().map_err(|_| usage())?,
        approval: arg("--approve")?.parse().map_err(|_| usage())?,
        grant: arg("--grant")?.parse().map_err(|_| usage())?,
        key: arg("--request")?,
    };
    let mut db = history()?;
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handler = signal_hook::flag::register(signal_hook::consts::SIGINT, flag.clone())
        .map_err(|_| Problem::failed("Cannot register interrupt handler."))?;
    let result = db.launch_until(&launch, &flag);
    signal_hook::low_level::unregister(handler);
    let receipt = result?;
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
    let mut text = format!("Simulation · {}", receipt.status);
    let mut results = vec![];
    for id in &receipt.runs {
        let view = db.inspect(*id, None)?;
        write!(text, "\nRun {}  {id}\n{}", view.number, summary(&view)).unwrap();
        results.push(view);
    }
    let ids = json!({"plan":receipt.plan,"request":receipt.request,"runs":receipt.runs});
    let mut response = Report::complete(
        ids,
        json!({"receipt":receipt,"results":results,"simulated":true}),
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
        let status:Option<String>=db.db.query_row(
            "SELECT status FROM current_runs JOIN requests ON requests.id=request_id WHERE run_id=?1",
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
    let focus = match flags {
        [] => None,
        ["--case", n] => Some((index(n)?, 1)),
        ["--case", n, "--trial", r] => Some((index(n)?, index(r)?)),
        _ => return Err(usage()),
    };
    let db = history()?;
    let id = db.resolve_run(name)?;
    let view = db.inspect(id, focus)?;
    let mut text = format!(
        "Simulation · run {} · {}\n{}",
        view.number,
        view.status,
        summary(&view)
    );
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
    Ok(Report::complete(
        json!({"run":id,"plan":view.plan}),
        data,
        text,
    ))
}
