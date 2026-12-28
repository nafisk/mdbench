use super::*;
use crate::author::discovery::scoring::{Candidate, Evaluation, Scores, Sheet};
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
    let mut text = format!("Default for drafts and answers   {name}\n");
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
        ["result", id] => {
            return Ok(scores(
                history()?.skill_score(id.parse().map_err(|_| usage())?)?,
            ));
        }
        [op @ ("edit" | "run" | "scores"), id, rest @ ..] => return scoring(op, id, rest),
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
            let db = history()?;
            let draft = db.discovery(id.parse().map_err(|_| usage())?)?;
            let book = db.workbook(&draft)?;
            let mut view = report(draft);
            view.data["ready"] = json!(book.ready.keys().collect::<Vec<_>>());
            view.data["scores"] = json!(book.scores);
            if !book.ready.is_empty() {
                write!(
                    view.text,
                    "\nReviewed copies   {} ready · {} saved scores",
                    book.ready.len(),
                    book.scores.len()
                )
                .unwrap();
            }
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
    let skill = capture(path.ok_or_else(usage)?)?;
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
    let earlier = previous.map(|id| history()?.discovery(id)).transpose()?;
    let plan = Plan::new(&skill, count, earlier.as_ref(), choice)?;
    if !local && approval.is_none() {
        let text = plan.summary(&skill)?;
        let unavailable = if crate::policy::grant::untrusted_job() {
            Some("Preview only. Use a trusted local session to approve.".to_owned())
        } else if choice == Choice::Apple && !discovery::ENABLED {
            Some(choice.details().to_owned())
        } else {
            discovery::require_clients(choice).err().map(|e| e.message)
        };
        let mut preview = Report::complete(
            json!({}),
            json!({
                "skill":skill.digest("instruction"),"requested":count,"previous":previous,
                "model":choice,"recipient":choice.identity(),
                "approval_summary":text,"included_usage_only":choice.external(),
                "initial_reviewers":3,"max_reviewers":discovery::REVIEW_LIMIT,
                "max_requests":discovery::max_requests(count),"dispatched":false,
                "on_device_build":discovery::ENABLED
            }),
            text,
        );
        if let Some(message) = unavailable {
            preview.warnings.push(message);
        } else {
            preview.ids["approval"] = json!(plan.id);
            write!(
                preview.text,
                "\nUse --approve {} for this request.",
                plan.id
            )
            .unwrap();
        }
        return Ok(preview);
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
        "Original skill draft {} · {} · {} of {} tests",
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
            if let Some(issue) = t.control_issue() {
                warnings.push(format!("Test {:02}. {issue}", i + 1));
            }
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
            if !t.alternative.is_empty() || !t.second_mistake.is_empty() {
                write!(
                    text,
                    "\n    Other valid answer {}\n    Other mistake {}",
                    inert(&t.alternative),
                    inert(&t.second_mistake)
                )
                .unwrap();
            }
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

fn scores(s: Scores) -> Report {
    let (count, average) = s.totals();
    let mut report = Report::complete(
        json!({"score":s.id,"discovery":s.discovery}),
        json!({"result":s,"scored":count,"average_percent":average,"by_model":s.by_model()}),
        s.summary(),
    );
    if count < s.trials.len() {
        report.status = crate::report::Status::Partial
    }
    report
}

fn scoring(op: &str, id: &str, args: &[&str]) -> Result<Report> {
    let db = history()?;
    let d = db.discovery(id.parse().map_err(|_| usage())?)?;
    let book = db.workbook(&d)?;
    if op == "scores" && args.is_empty() {
        let text = book
            .scores
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(Report::complete(
            json!({"discovery":d.id}),
            json!({"scores":book.scores,"ready":book.ready.keys().collect::<Vec<_>>()}),
            text,
        ));
    }
    let (mut only, mut model, mut approval, mut source) = (None, None, None, None);
    for pair in args.chunks(2) {
        match pair {
            ["--case", n] if only.is_none() => {
                only = Some(n.parse::<usize>().map_err(|_| usage())?)
            }
            ["--model", name] if op == "run" && model.is_none() => {
                model = Some(Choice::parse(name)?)
            }
            ["--approve", id] if approval.is_none() => {
                approval = Some(id.parse::<Digest>().map_err(|_| usage())?)
            }
            [kind @ ("--file" | "--skill" | "--answers"), path] if source.is_none() => {
                source = Some((*kind, *path))
            }
            _ => return Err(usage()),
        }
    }
    let file = |name: &str| -> Result<String> {
        let text = read_file(name)?;
        if !crate::evidence::structured::unique(&text) {
            return Err(usage());
        }
        Ok(text)
    };
    if op == "edit" {
        let n = only.ok_or_else(usage)?;
        let row = d.selected().get(n.wrapping_sub(1)).ok_or_else(usage)?;
        let t = row
            .test
            .as_ref()
            .ok_or_else(|| Problem::invalid("case", "Choose a completed draft."))?;
        if source.is_none() && approval.is_none() {
            let sheet = book
                .ready
                .get(&n)
                .map_or_else(|| Sheet::from_test(t), |c| c.sheet.clone());
            return Ok(Report::complete(
                json!({"discovery":d.id}),
                json!({"sheet":sheet,"audit":row.audit}),
                serde_json::to_string_pretty(&sheet).map_err(|_| usage())?,
            ));
        }
        let Some(("--file", path)) = source else {
            return Err(usage());
        };
        let sheet: Sheet = serde_json::from_str(&file(path)?)
            .map_err(|_| Problem::invalid("sheet", "Use the JSON template from discover edit."))?;
        let id = db.check_sheet(&d, n, &sheet, approval)?;
        let text = if approval.is_some() {
            format!("Test {n:02} ready. No evaluation started.")
        } else {
            format!(
                "{}\n\n{}\n\nReview these controls, then repeat with --approve {id}",
                row.audit
                    .as_ref()
                    .map_or("No independent review", |a| a.reason.as_str()),
                sheet.summary()
            )
        };
        return Ok(Report::complete(
            json!({"discovery":d.id,"approval":id}),
            json!({"sheet":sheet,"audit":row.audit,"validated":true,"saved":approval.is_some()}),
            text,
        ));
    }
    if op != "run" {
        return Err(usage());
    }
    let candidate = match source {
        Some(("--skill", path)) => {
            let choice = model
                .or(d.answer_model(db.authoring_model()?))
                .ok_or_else(|| {
                    Problem::invalid(
                        "model",
                        "Choose an answer model with --model or supply --answers.",
                    )
                })?;
            Candidate::Model(choice, capture(path)?)
        }
        Some(("--answers", path)) if model.is_none() => {
            Candidate::Supplied(serde_json::from_str(&file(path)?).map_err(|_| {
                Problem::invalid(
                    "answers",
                    "Use a JSON object with test numbers and text answers.",
                )
            })?)
        }
        _ => return Err(usage()),
    };
    let plan = Evaluation::prepare(&d, &book, only, candidate)?;
    if let Some(id) = approval {
        let signals =
            Interrupts::listen().map_err(|_| Problem::failed("Cannot handle cancellation."))?;
        return Ok(scores(db.evaluate(plan, id, &signals.flag, |_| {})?));
    }
    let id = plan.approval();
    Ok(Report::complete(
        json!({"approval":id,"discovery":d.id}),
        json!({"summary":plan.summary,"dispatched":false, "model":plan.model(),
            "recipient":plan.model().map(Choice::identity), "max_requests":plan.requests(),
            "included_usage_only":plan.model().is_some_and(Choice::external)}),
        format!("{}\nRepeat with --approve {id}", plan.summary),
    ))
}
