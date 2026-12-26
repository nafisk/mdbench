use super::*;
use mdbench::import::Inspection;

pub(super) fn heading(f: &mut Frame, saved: &Inspection) {
    let d = &saved.document;
    let mode = match d.source.simulated {
        Some(true) => "Simulated",
        Some(false) => "Reported",
        None => "Unknown",
    };
    let n = |v: Option<usize>| v.map_or_else(|| "?".into(), |n| n.to_string());
    f.pair(&format!("Imported · {}", d.source.name), mode, false);
    let trials = d.trials.map_or_else(
        || "Trials unknown".into(),
        |c| format!("{}/{} trials", c.observed(), c.planned()),
    );
    f.pair(
        &format!(
            "{}/{} selected",
            n(d.selection.selected),
            n(d.selection.total)
        ),
        &trials,
        false,
    );
}

pub(super) fn label(saved: &Inspection, index: usize) -> (&str, String) {
    let d = &saved.document;
    if let Some(case) = d.cases.get(index) {
        let status = match case.trials.as_slice() {
            [] => "Unavailable".into(),
            [t] => t
                .failure
                .clone()
                .unwrap_or_else(|| match t.measurements.as_slice() {
                    [] => "No metrics".into(),
                    [m] => metric(m),
                    ms => format!("{} metrics", ms.len()),
                }),
            ts => format!("{} trials", ts.len()),
        };
        return (case.id.as_deref().unwrap_or("Unknown case"), status);
    }
    let m = &d.reported[index - d.cases.len()];
    (&m.measure.name, metric(m))
}

pub(super) fn inspect(saved: &Inspection, index: usize) -> Overlay {
    let d = &saved.document;
    let Some(case) = d.cases.get(index) else {
        let m = &d.reported[index - d.cases.len()];
        let mut body = metric_detail(m);
        if let Some(actual) = saved.recomputed.iter().find(|a| a.measure == m.measure) {
            write!(body, "\nRecomputed  {}", metric(actual)).unwrap();
        } else {
            body.push_str("\nRecomputation unavailable.");
        }
        return Overlay::new("Reported total", body);
    };
    let mut body = String::new();
    for trial in &case.trials {
        writeln!(
            body,
            "Trial  {}",
            inert(trial.id.as_deref().unwrap_or("unknown"))
        )
        .unwrap();
        if let Some(reason) = &trial.failure {
            writeln!(body, "{}", inert(reason)).unwrap();
        }
        for (k, v) in &trial.annotations {
            writeln!(body, "{}  {}", inert(k), inert(v)).unwrap();
        }
        for m in &trial.measurements {
            writeln!(body, "\n{}", metric_detail(m)).unwrap();
        }
        for a in &trial.attempts {
            writeln!(body, "\n{}  {}", inert(&a.stage), inert(&a.state)).unwrap();
            if let Some(reason) = &a.failure {
                writeln!(body, "{}", inert(reason)).unwrap();
            }
            for (label, state) in [
                ("Answer", a.answer),
                ("Capture", a.capture),
                ("Verifier", a.verification),
            ] {
                if let Some(state) = state {
                    writeln!(body, "{label}  {state:?}").unwrap();
                }
            }
        }
    }
    body.push_str("\nAnswer bodies unavailable in public reports.");
    Overlay::new(
        format!("Test · {}", case.id.as_deref().unwrap_or("unknown")),
        body,
    )
}

pub(super) fn details(saved: &Inspection) -> Overlay {
    let d = &saved.document;
    let mut body = String::from(
        "Read only · no runnable inputs or private answers.\nRerun and regrade unavailable.\n",
    );
    if let Some(n) = d.source.retries {
        writeln!(body, "Job retries  {n}").unwrap();
    }
    for note in d.omissions.iter().chain(&d.limitations) {
        writeln!(body, "{}", inert(note)).unwrap();
    }
    if !saved.comparable() {
        body.push_str("\nComparison unavailable\n");
        for reason in &saved.reasons {
            writeln!(body, "{}", inert(reason)).unwrap();
        }
    }
    write!(
        body,
        "\nSource  {}\nRun  {}\nRevision  {}",
        inert(&d.source.adapter),
        inert(d.source.run.as_deref().unwrap_or("unknown")),
        inert(d.source.revision.as_deref().unwrap_or("unknown"))
    )
    .unwrap();
    for (k, v) in &d.selection.filters {
        write!(body, "\n{}  {}", inert(k), inert(v)).unwrap();
    }
    for (k, v) in &d.selection.excluded {
        write!(body, "\nExcluded  {}  {}", inert(k), inert(v)).unwrap();
    }
    Overlay::new("Report details", body)
}
