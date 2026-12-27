use super::*;
use crate::author::discovery::{self, Choice, Discovery, Plan};

pub(super) fn settings(args: &[&str]) -> Result<Report> {
    let selection = match args {
        [] | ["--check"] => None,
        ["--model", name] => Some(Choice::parse(name)?),
        _ => return Err(usage()),
    };
    let db = history()?;
    if let Some(choice) = selection {
        db.set_authoring_model(choice)?;
    }
    let default = db.authoring_model()?;
    let checked = (args == ["--check"])
        .then(|| discovery::connected(&std::sync::atomic::AtomicBool::new(false)));
    let name = default.map_or("Choose a model", Choice::label);
    let mut text = format!("Default for new tests   {name}\n");
    for m in Choice::ALL {
        write!(
            text,
            "\n{:<10} {:<14} {}",
            m.key(),
            m.status(checked.as_deref()),
            m.details()
        )
        .unwrap();
    }
    text.push_str(
        "\n\nSign in using codex login or agy. Use settings --check to check both clients.",
    );
    Ok(Report::complete(
        json!({}),
        json!({"default":default, "checks_passed":checked,"choices": Choice::ALL,"dispatched":false}),
        text,
    ))
}

pub(super) fn run(args: &[&str]) -> Result<Report> {
    match args {
        ["list"] => {
            let ids = history()?.discoveries()?;
            let text = ids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            return Ok(Report::complete(json!({}), json!({"drafts":ids}), text));
        }
        ["show", id] => {
            let draft = history()?.discovery(id.parse().map_err(|_| usage())?)?;
            let mut view = report(draft);
            view.status = crate::report::Status::Complete;
            return Ok(view);
        }
        _ => {}
    }
    let mut args = args.iter().copied();
    let (mut path, mut tests, mut previous) = (None, None, None);
    let (mut selected, mut approval, mut local) = (None, None, false);
    while let Some(flag) = args.next() {
        match flag {
            "--skill" if path.is_none() => path = Some(args.next().ok_or_else(usage)?),
            "--tests" if tests.is_none() => {
                tests = Some(draft::count(args.next().ok_or_else(usage)?).map_err(select_error)?)
            }
            "--after" if previous.is_none() => {
                previous = Some(
                    args.next()
                        .ok_or_else(usage)?
                        .parse()
                        .map_err(|_| usage())?,
                )
            }
            "--model" if selected.is_none() && !local => {
                selected = Some(Choice::parse(args.next().ok_or_else(usage)?)?)
            }
            "--approve" if approval.is_none() && !local => {
                approval = Some(args.next().ok_or_else(usage)?)
            }
            "--on-device" if !local && selected.is_none() && approval.is_none() => local = true,
            _ => return Err(usage()),
        }
    }
    let Skill::Reviewed(skill) = capture(path.ok_or_else(usage)?)? else {
        return Err(usage());
    };
    let count = tests.unwrap_or(Setup::default().count);
    let choice = if local {
        Choice::Apple
    } else if let Some(m) = selected {
        m
    } else if crate::policy::grant::untrusted_job() {
        Choice::Both
    } else {
        history()?.authoring_model()?.unwrap_or(Choice::Both)
    };
    let plan = Plan::new(&skill, count, previous, choice)?;
    if !local && approval.is_none() {
        let text = plan.summary(&skill)?;
        return Ok(Report::complete(
            json!({"approval":plan.id}),
            json!({
                "skill":skill.digest("instruction"),"requested":count,"previous":previous,
                "model":choice,"recipient":choice.identity(),
                "approval_summary":text,"included_usage_only":choice.external(),
                "initial_reviewers":3,"max_reviewers":discovery::REVIEW_LIMIT,
                "max_requests":discovery::REVIEW_LIMIT+2*count,"dispatched":false,
                "on_device_build":discovery::ENABLED
            }),
            format!("{text}\nUse --approve {} for this request.", plan.id),
        ));
    }
    if !local && approval != Some(plan.id.to_string().as_str()) {
        return Err(Problem::invalid(
            "approval",
            "Review the current skill, model and scope before approving.",
        ));
    }
    let signals =
        Interrupts::listen().map_err(|_| Problem::failed("Cannot handle cancellation."))?;
    let db = history()?;
    Ok(report(db.discover(&skill, plan, &signals.flag, |_| {})?))
}

fn report(d: Discovery) -> Report {
    let mut text = format!(
        "Unverified skill draft {} · {} · {} of {} tests · no evaluation",
        d.id,
        inert(&d.model),
        d.completed(),
        d.requested
    );
    let mut warnings = Vec::new();
    if d.ranked.is_empty() {
        write!(text, "\nSaved reviews   {}", d.reviews.len()).unwrap();
        for (role, ideas) in &d.reviews {
            write!(text, "\n{}", inert(role)).unwrap();
            for idea in ideas {
                write!(text, "\n    {} · line {}", inert(&idea.title), idea.line).unwrap();
            }
        }
    }
    for (i, row) in d.selected().iter().enumerate() {
        write!(
            text,
            "\n{:02}  {}   Priority {} · {} reviewers",
            i + 1,
            inert(&row.idea.title),
            row.priority,
            row.reviewers.len()
        )
        .unwrap();
        if let Some(t) = &row.test {
            if let Some(note) = t.review_note() {
                warnings.push(format!("Test {:02}. {note}", i + 1));
            }
            write!(
                text,
                "\n    Task {}\n    Setup {}\n    Rule (line {}) {}\n    Expected {}\n    Checks {}\n    Counterexample {}",
                inert(&t.task), inert(&t.setup), row.idea.line, inert(&row.idea.quote),
                inert(&t.expected), inert(&t.checks.join(" · ")), inert(&t.counterexample)
            )
            .unwrap();
            if let Some(a) = &row.audit {
                let label = if a.needs_revision {
                    "Needs revision"
                } else {
                    "Independent review"
                };
                write!(text, "\n    {label} {}", inert(&a.reason)).unwrap();
            } else {
                warnings.push(format!("Test {:02} has no independent review.", i + 1));
            }
        } else {
            write!(
                text,
                "   {}",
                inert(row.issue.as_deref().unwrap_or("Pending"))
            )
            .unwrap();
        }
    }
    let short = d.completed() < d.requested;
    let partial = short
        || d.selected()
            .iter()
            .any(|r| r.test.is_some() && r.audit.is_none() && r.issue.is_some());
    let mut response = Report::complete(
        json!({"discovery":d.id}),
        json!({"draft":d,"tests":d.selected(),"completed":d.completed(),"partial":partial,"validated":false,"trials":0}),
        text,
    );
    response.warnings.extend(warnings);
    if partial {
        response.status = crate::report::Status::Partial;
    }
    if short {
        response.warnings.push(
            "Fewer complete drafts than requested. Inspect overlaps and unfinished work.".into(),
        );
    }
    response
}
