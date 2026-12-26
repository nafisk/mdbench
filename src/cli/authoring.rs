//! Headless draft operations. The ordinary run path owns approval and receipts.
use super::*;
use crate::author::{AuthorPlan, Operation};
use serde_json::Value;

pub(super) fn plan(args: &[&str]) -> Result<Report> {
    let mut db = history()?;
    let draft_id = |s: &str| s.parse::<ActivityId>().map_err(|_| usage());
    let count = |s: &str| draft::count(s).map_err(select_error);
    let id = match args {
        ["--validate", id, rest @ ..] => {
            match rest {
                [] => {}
                ["--settings", file] => {
                    let raw = read_file(file)?;
                    if !crate::evidence::structured::unique(&raw) {
                        return Err(usage());
                    }
                    let config: Value = serde_json::from_str(&raw).map_err(|_| usage())?;
                    if config != json!({"policy":"controls-v1","recipient":"local","ceiling":0}) {
                        return Err(Problem::invalid(
                            "validation",
                            "Use the local controls-v1 policy with a zero ceiling.",
                        ));
                    }
                }
                _ => return Err(usage()),
            }
            db.plan_validation(draft_id(id)?)?
        }
        ["--draft", id, rest @ ..] => {
            let conditions = match rest {
                [] => Conditions::Skill,
                ["--without-skill"] => Conditions::WithoutSkill,
                ["--compare-without-skill"] => Conditions::Compare,
                _ => return Err(usage()),
            };
            let plan = db.plan_authored(draft_id(id)?, conditions, Settings::default())?;
            return show_plan(&db, plan, false, None);
        }
        ["--continue-draft", id] => {
            let id = draft_id(id)?;
            if db.author_draft(id)?.slots.iter().any(|s| s.item.is_none()) {
                db.plan_author_change(id, Operation::Create, 0)?
            } else {
                db.plan_validation(id)?
            }
        }
        ["--reconcile-draft", id] => db.plan_author_recovery(draft_id(id)?)?,
        ["--extend", id, "--tests", total] => {
            db.plan_author_change(draft_id(id)?, Operation::Extend, count(total)?)?
        }
        [op @ ("--repair" | "--propose-checks"), id, "--case", n] => {
            let action = if *op == "--repair" {
                Operation::Repair
            } else {
                Operation::ProposeChecks
            };
            db.plan_author_change(draft_id(id)?, action, count(n)?)?
        }
        _ if args.contains(&"--generate") => {
            let mut args = args.iter().copied();
            let (mut skill, mut tests, mut generate) = (None, None, false);
            while let Some(flag) = args.next() {
                match flag {
                    "--skill" if skill.is_none() => skill = Some(args.next().ok_or_else(usage)?),
                    "--tests" if tests.is_none() => {
                        tests = Some(count(args.next().ok_or_else(usage)?)?)
                    }
                    "--generate" if !generate => generate = true,
                    _ => return Err(usage()),
                }
            }
            if !generate {
                return Err(usage());
            }
            let Skill::Reviewed(skill) = capture(skill.ok_or_else(usage)?)? else {
                return Err(usage());
            };
            let pack = db.authoring_pack()?;
            db.plan_author(&pack, &skill, tests.unwrap_or(Setup::default().count))?
        }
        _ => return Err(usage()),
    };
    review(&db, id, false)
}

pub(super) fn review(db: &Store, id: Digest, detail: bool) -> Result<Report> {
    if let Some(target) = db.recovery_target(id)? {
        let original = db.receipt(target)?;
        let plan = db
            .author_plan(original.plan)?
            .ok_or(store::Error::Corrupt)?;
        return Ok(Report::complete(
            json!({"plan":id,"draft":plan.draft,"request":target}),
            json!({"operation":"reconcile_draft","simulated":true,"trials":0}),
            format!(
                "Reconcile local owner · draft {}\nNo dispatch\nPlan {id}",
                plan.draft
            ),
        ));
    }
    let plan = db.author_plan(id)?.ok_or(usage())?;
    let n = plan.tasks.len();
    let action = if let Some(v) = &plan.validation {
        format!(
            "Check {n} tests · {} controls · {} executions · {} model calls",
            v.controls, v.executions, v.model_calls
        )
    } else {
        let verb = match plan.provenance.operation {
            Operation::Create => "Create",
            Operation::Extend => "Add",
            Operation::Repair => "Repair",
            Operation::ProposeChecks => "Propose checks for",
        };
        format!("{verb} {n} test{}", if n == 1 { "" } else { "s" })
    };
    let mut text = format!(
        "{action}\nLocal simulation · ceiling 0 · no trials\nDraft {}\nPlan {id}",
        plan.draft
    );
    let mut data = json!({"operation":plan.stage(),"simulated":true,"trials":0,"count":n,"ceiling":0,
        "recipients":["local"],"revision":plan.revision,"tasks":plan.tasks,"validation":plan.validation,
        "instructions":plan.provenance.policy,"generator":plan.provenance.generator,"action":plan.validation.is_none().then_some(plan.provenance.operation)});
    if detail {
        for task in &plan.tasks {
            write!(text, "\n{:>2}  {}", task.position, inert(&task.case)).unwrap()
        }
        data["review"] = json!(plan);
    }
    Ok(Report::complete(
        json!({"plan":id,"draft":plan.draft}),
        data,
        text,
    ))
}

pub(super) fn draft(db: &Store, id: ActivityId, op: &str, args: &[&str]) -> Result<Report> {
    match (op, args) {
        ("show", []) => {}
        ("edit", ["--at-revision", rev, "--case", n, "--file", path]) => {
            let item = serde_json::from_str(&read_file(path)?).map_err(|_| usage())?;
            db.edit_author_slot(
                id,
                rev.parse().map_err(|_| usage())?,
                n.parse().map_err(|_| usage())?,
                &item,
            )?
        }
        (op @ ("accept-checks" | "decline-checks"), ["--at-revision", rev, "--case", n]) => db
            .review_proposal(
                id,
                rev.parse().map_err(|_| usage())?,
                n.parse().map_err(|_| usage())?,
                op == "accept-checks",
            )?,
        _ => return Err(usage()),
    }
    let draft = db.author_draft(id)?;
    let mut text = format!("Draft {id} · revision {}", draft.revision);
    let mut cases = vec![];
    for slot in draft.slots {
        let state = slot.status();
        let explanation = db.validation_issue(id, &slot)?;
        write!(
            text,
            "\n{:>2}  {}   {state}",
            slot.task.position,
            inert(&slot.task.case)
        )
        .unwrap();
        if let Some(message) = explanation {
            write!(text, "\n    {message}").unwrap()
        }
        let item=slot.item.map(|s|json!({"assignment":s.assignment,"setup":s.setup,"checks":s.checks,"improvements":s.improvements,"expected_present":s.expected.is_some()}));
        let proposal = slot
            .proposal
            .map(|s| json!({"checks":s.checks,"improvements":s.improvements}));
        cases.push(json!({"id":slot.task.case,"position":slot.task.position,"state":state,"explanation":explanation,"item":item,"proposal":proposal,"validation":slot.validation}));
    }
    Ok(Report::complete(
        json!({"draft":id}),
        json!({"revision":draft.revision,"count":cases.len(),"cases":cases,"simulated":true}),
        text,
    ))
}

pub(super) fn receipt(plan: AuthorPlan, receipt: crate::run::Receipt, replay: bool) -> Report {
    let mut response = Report::complete(
        json!({"plan":receipt.plan,"draft":plan.draft,"request":receipt.request,"runs":[]}),
        json!({"receipt":receipt,"simulated":true,"operation":plan.stage()}),
        format!(
            "Draft {} · {}\nInspect with mdbench draft show {}",
            plan.draft, receipt.status, plan.draft
        ),
    );
    if replay && receipt.status != "complete" {
        response.status = receipt.exit();
        response.errors.push(Problem {
            code: "incomplete",
            status: response.status,
            message: "Inspect the saved draft and resolve outstanding work before continuing."
                .into(),
        });
    }
    response
}
