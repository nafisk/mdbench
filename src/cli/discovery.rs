use super::*;
use crate::author::discovery::{self, Discovery};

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
            return Ok(report(
                history()?.discovery(id.parse().map_err(|_| usage())?)?,
            ));
        }
        _ => {}
    }
    let mut args = args.iter().copied();
    let (mut path, mut tests, mut previous, mut approved) = (None, None, None, false);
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
            "--on-device" if !approved => approved = true,
            _ => return Err(usage()),
        }
    }
    let Skill::Reviewed(skill) = capture(path.ok_or_else(usage)?)? else {
        return Err(usage());
    };
    let count = tests.unwrap_or(Setup::default().count);
    let text = discovery::preview(&skill, count, previous)?;
    if !approved {
        return Ok(Report::complete(
            json!({}),
            json!({"skill":skill.digest("instruction"),"requested":count,"previous":previous,
        "initial_reviewers":3,"max_reviewers":discovery::REVIEW_LIMIT,"max_requests":discovery::REVIEW_LIMIT+2*count,"dispatched":false,"on_device_build":discovery::ENABLED}),
            format!("{text}\nUse --on-device to approve this local authoring request."),
        ));
    }
    let signals =
        Interrupts::listen().map_err(|_| Problem::failed("Cannot handle cancellation."))?;
    let db = history()?;
    Ok(report(db.discover(
        &skill,
        count,
        previous,
        &signals.flag,
        |_| {},
    )?))
}

fn report(d: Discovery) -> Report {
    let mut text = format!(
        "Unverified skill draft {} · {} of {} tests · no evaluation",
        d.id,
        d.completed(),
        d.requested
    );
    let mut warnings = Vec::new();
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
        } else if let Some(issue) = &row.issue {
            writeln!(text, "   {}", inert(issue)).unwrap();
        }
    }
    let mut response = Report::complete(
        json!({"discovery":d.id}),
        json!({"draft":d,"tests":d.selected(),"completed":d.completed(),"validated":false,"trials":0}),
        text,
    );
    response.warnings.extend(warnings);
    if d.selected()
        .iter()
        .any(|r| r.test.is_some() && r.audit.is_none() && r.issue.is_some())
    {
        response.status = crate::report::Status::Partial;
    }
    if d.completed() < d.requested {
        response.status = crate::report::Status::Partial;
        response.warnings.push(
            "Fewer complete drafts than requested. Inspect overlaps and unfinished work.".into(),
        )
    }
    response
}
