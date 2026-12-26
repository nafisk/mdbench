//! Bind a single confirmation to one immutable local plan.
use super::frame::Confirm;
use mdbench::{
    cli,
    identity::{ActivityId, Digest},
    plan::{Condition, review::Review},
    policy::{Settings, grant::Consent},
    report::{Problem, Result},
    run::{Launch, Receipt},
    store::Store,
};
use std::{fmt::Write, sync::atomic::AtomicBool};

pub(super) fn id() -> Result<ActivityId> {
    ActivityId::new().map_err(|_| Problem::failed("Could not allocate a local ID."))
}

pub(super) fn settings(s: &Settings) -> String {
    let mut text = String::new();
    for (name, stage) in
        std::iter::once(("Execute", &s.execution)).chain(s.judge.as_ref().map(|j| ("Judge", j)))
    {
        let r = &stage.resources;
        writeln!(text,"{name}   {} / {}\nRecipient   {}\nRetries     {}\nLimit       {}s, {} bytes output\nMemory      {} bytes\nStorage     {} bytes\nProcesses   {}\n",
            stage.agent,stage.model,stage.recipient,stage.retries,r.seconds,r.output_bytes,r.memory_bytes,r.storage_bytes,r.processes).unwrap();
    }
    if let Some(p) = &s.projection {
        writeln!(
            text,
            "Judge receives {:?}\n{} bytes maximum, {}\n",
            p.fields, p.bytes, p.redaction
        )
        .unwrap();
    }
    let a = &s.aggregate;
    write!(text,"Total cap   {}s, {} processes\nMemory      {} bytes\nStorage     {} bytes\nOutput      {} bytes\nBudget      {} units",a.seconds,a.processes,a.memory_bytes,a.storage_bytes,a.output_bytes,s.budget).unwrap();
    text
}

fn disclosure(r: &Review, scope: &Consent) -> String {
    let policy = scope.scope();
    let c = &r.candidate;
    if let Some(g) = &r.regrade {
        let judge = r
            .settings
            .judge
            .as_ref()
            .expect("verified judge-only profile");
        return format!(
            "Grade saved answers only\nLocal simulation · $0\nNo new executions or network calls\n\nRun {}\nOne condition · {} tests × {} trials\nUp to {} judgments\nRecipient  {}\nJudge  {}\nData  Saved patch and public checks\nPolicy  {}\nOriginal grades stay available.\n\nExpires at Unix time {}\nPlan  {}",
            g.run,
            c.members().len(),
            c.repetitions(),
            r.estimate.judge_attempts,
            judge.recipient,
            judge.model,
            g.policy,
            policy.expires,
            policy.plan
        );
    }
    let mut text = format!(
        "Approval for this exact plan\nLocal simulation only · $0\nNo network or external model\n\n{} · {}\n{} tests × {} conditions × {} trials\n{} trials total\n{} execution and {} judge attempts max\n\nRecipients  {}\nData  Public tasks and starter files\n",
        c.source().name,
        c.source().release,
        c.members().len(),
        c.conditions().len(),
        c.repetitions(),
        c.slots(),
        r.estimate.execution_attempts,
        r.estimate.judge_attempts,
        policy.recipients.join(", ")
    );
    if let Some(pilot) = &r.pilot {
        let target = match pilot.target {
            mdbench::calibration::Target::ScoreAtLeastEight => "≥8/10",
            mdbench::calibration::Target::BinarySuccess => "success = 1",
        };
        text.insert_str(0,&format!("Target {target} · five trials per condition\nRandomized pairs · blinded grading\nFresh pilot approval · recorded samples only\n\n"));
    }
    for condition in c.conditions() {
        match condition {
            Condition::Skill(pin) => writeln!(text, "Reviewed skill  {pin}").unwrap(),
            Condition::WithoutSkill => text.push_str("Without skill\n"),
        }
    }
    if !r.files.is_empty() {
        writeln!(text, "{} reviewed files", r.files.len()).unwrap();
    }
    if !r.retirements.is_empty() {
        text.push_str("Warning  Includes retired cases.\n");
    }
    write!(text,"\n{}\n\nVerifier  {:?}\nScoring  {:?}\nPrivate local history\nExpires at Unix time {}\nPlan  {}",settings(&r.settings),r.capabilities.verifier,c.policy(),policy.expires,policy.plan).unwrap();
    text
}

pub(super) struct Approval {
    pub dialog: Confirm,
    consent: Consent,
    warning: bool,
    author: Option<ActivityId>,
    plan: Digest,
}

impl Approval {
    pub fn review(db: &Store, plan: Digest) -> Result<Self> {
        if let Some(draft) = db.author_plan(plan)? {
            let consent = db.simulation_consent(plan)?;
            let n = draft.tasks.len();
            let (title, action, detail) = if let Some(check) = &draft.validation {
                (
                    "Validate tests?",
                    "Validate",
                    format!(
                        "{n} tests · {} recorded controls\nNo execution or judge calls",
                        check.controls
                    ),
                )
            } else {
                use mdbench::author::Operation::*;
                let (title, action) = match draft.provenance.operation {
                    Create if draft.revision > 0 => ("Continue draft?", "Continue"),
                    Create => ("Create recorded tests?", "Create tests"),
                    Extend => ("Add tests?", "Add tests"),
                    Repair => ("Restore recorded test?", "Restore"),
                    ProposeChecks => ("Propose checks?", "Propose"),
                };
                (
                    title,
                    action,
                    if n == 1 {
                        format!(
                            "Test {:02}  {}",
                            draft.tasks[0].position, draft.tasks[0].case
                        )
                    } else {
                        format!("{n} tests from the local library")
                    },
                )
            };
            let dialog = Confirm::new(
                title,
                format!(
                    "{detail}\nLocal simulation · $0 · no trials\nSkill withheld from this stage\n\nGrant expires at {}\nPlan  {plan}",
                    consent.scope().expires
                ),
                action,
            );
            return Ok(Self {
                dialog,
                consent,
                warning: false,
                plan,
                author: Some(draft.draft),
            });
        }
        let r = db.review(plan)?;
        let consent=db.simulation_consent(plan).map_err(|_|Problem::invalid("scope",
            "Cannot approve this plan. Check the recorded profile, input roots, private history and operator session."))?;
        let dialog = Confirm::new(
            "Approve local simulation?",
            disclosure(&r, &consent),
            "Approve and run",
        );
        Ok(Self {
            dialog,
            consent,
            warning: !r.retirements.is_empty(),
            author: None,
            plan,
        })
    }

    pub fn summary(&self, db: &Store) -> Result<String> {
        Ok(disclosure(&db.review(self.plan)?, &self.consent))
    }

    pub fn covered(&self) -> bool {
        !self.warning && self.consent.existing().is_some()
    }

    pub fn accept(self) -> Result<Approved> {
        let mut db = cli::history()?;
        let key = id()?.to_string();
        let grant = self.consent.approve(&mut db, self.plan)?;
        Ok(Approved {
            plan: self.plan,
            grant,
            key,
            resume: None,
            author: self.author,
        })
    }
}

pub(super) struct Approved {
    pub plan: Digest,
    pub grant: ActivityId,
    pub key: String,
    pub resume: Option<(ActivityId, Digest)>,
    author: Option<ActivityId>,
}

impl Approved {
    pub fn perform(&self, stop: &AtomicBool) -> Result<Receipt> {
        let mut store = cli::history()?;
        let mut launch = Launch {
            plan: self.plan,
            approval: self.plan,
            grant: self.grant,
            key: &self.key,
        };
        if self.author.is_some() {
            return store.run_author(&launch, stop);
        }
        if let Some((run, approval)) = self.resume {
            launch.approval = approval;
            store.continue_run(run, &launch, stop)
        } else {
            store.launch_until(&launch, stop)
        }
    }
}

/// Keep ownership through native shutdown, including signal exit and unwinding.
pub(super) struct Active {
    pub key: String,
    pub resume: Option<ActivityId>,
    pub author: Option<ActivityId>,
    pub stop: std::sync::Arc<AtomicBool>,
    task: Option<std::thread::JoinHandle<Result<Receipt>>>,
}

impl Active {
    pub fn start(work: Approved) -> Result<Self> {
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let key = work.key.clone();
        let author = work.author;
        let resume = work.resume.map(|(run, _)| run);
        let task = std::thread::Builder::new()
            .name("mdbench-launch".into())
            .spawn(move || work.perform(&flag))
            .map_err(|_| Problem::failed("Could not start local worker."))?;
        Ok(Self {
            stop,
            key,
            author,
            resume,
            task: Some(task),
        })
    }
    pub fn finished(&mut self) -> Option<Result<Receipt>> {
        if !self.task.as_ref()?.is_finished() {
            return None;
        }
        Some(
            self.task
                .take()?
                .join()
                .unwrap_or_else(|_| Err(Problem::failed("Launch interrupted. Check history."))),
        )
    }
}

impl Drop for Active {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(handle) = self.task.take() {
            let _ = handle.join();
        }
    }
}
