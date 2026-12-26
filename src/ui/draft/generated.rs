//! Generated rows stay in the existing list. A refresh replaces saved data
//! while the terminal owns the cursor and the open test.
use super::*;
use mdbench::{
    author::{AuthorDraft, Operation},
    identity::ActivityId,
};

pub(super) struct Saved {
    pub draft: AuthorDraft,
    pub pending: Option<Digest>,
    pub issues: Vec<Option<&'static str>>,
}

impl Review {
    pub(in crate::ui) fn authored(db: &Store, id: ActivityId) -> Result<Self> {
        let saved = db.author_draft(id)?;
        let original = db
            .author_plan(saved.original)?
            .ok_or_else(|| Problem::failed("Draft source unavailable."))?;
        let pack = db.pinned_pack(original.source, None)?;
        let config = draft::Setup {
            source: Some(pack.manifest().source.clone()),
            count: saved.slots.len(),
            ..Default::default()
        };
        let mut rows = Draft::select(&[&pack], config, |_, _| true)
            .map_err(|_| Problem::failed("Cannot open these tests."))?;
        let mut issues = vec![];
        for s in &saved.slots {
            issues.push(db.validation_issue(id, s)?);
            if let Some(item) = &s.item {
                rows.edit(&s.task.case, item.clone())
                    .map_err(|_| Problem::failed("Saved test unavailable."))?;
            }
        }
        let mut review = Self::new(rows, pack, Skill::NoSkill);
        review.saved = Some(Saved {
            draft: saved,
            pending: db.pending_author_request(id)?,
            issues,
        });
        Ok(review)
    }

    pub(in crate::ui) fn refresh(&mut self, mut next: Self) {
        let cfg = self.draft.setup();
        next.draft.workload(cfg.conditions, cfg.trials, cfg.workers);
        next.settings = self.settings.clone();
        next.row = self.row.min(next.draft.rows().len() - 1);
        next.first = self.first;
        if matches!(self.panel, Panel::Test { .. }) {
            next.panel = std::mem::replace(&mut self.panel, Panel::List)
        }
        next.dialog = self.dialog.take();
        *self = next;
    }

    fn approve_job(&mut self, db: &Store, pin: Digest) -> Result<Action> {
        self.panel = Panel::Approve(Box::new(Approval::review(db, pin)?));
        Ok(Action::Stay)
    }
    pub(super) fn generate(&mut self) -> Result<Action> {
        let Skill::Reviewed(skill) = &self.skill else {
            return Err(Problem::invalid(
                "skill",
                "Select a skill before creating tests.",
            ));
        };
        if self.draft.label() == draft::Label::Modified || self.draft.source().name != cli::BUILTIN
        {
            return Err(Problem::invalid(
                "draft",
                "Start from an unchanged CLI maintenance selection.",
            ));
        }
        let mut db = cli::history()?;
        let pack = db.authoring_pack()?;
        let pin = db.plan_author(&pack, skill, self.draft.rows().len())?;
        self.approve_job(&db, pin)
    }
    pub(super) fn save_item(&mut self, item: Custom) -> Result<Action> {
        let saved = self.saved.as_ref().unwrap();
        let d = &saved.draft;
        let db = cli::history()?;
        db.edit_author_slot(d.id, d.revision, (self.row + 1) as u32, &item)?;
        self.refresh(Self::authored(&db, d.id)?);
        Ok(Action::Stay)
    }

    pub(super) fn proposal(&mut self, accept: bool) -> Result<Action> {
        let d = &self.saved.as_ref().unwrap().draft;
        let db = cli::history()?;
        db.review_proposal(d.id, d.revision, (self.row + 1) as u32, accept)?;
        self.refresh(Self::authored(&db, d.id)?);
        Ok(Action::Stay)
    }

    pub(super) fn resolve(&mut self, request: Digest) -> Result<Action> {
        let db = cli::history()?;
        let d = &self.saved.as_ref().unwrap().draft;
        db.reconcile_author(request)?;
        self.refresh(Self::authored(&db, d.id)?);
        Ok(Action::Stay)
    }

    pub(super) fn saved_key(&mut self, key: KeyCode, height: usize) -> Result<Action> {
        use KeyCode::*;
        let state = self.saved.as_ref().unwrap();
        let d = &state.draft;
        let slot = &d.slots[self.row];
        let n = self.row + 1;
        let cfg = self.draft.setup();
        match key {
            Escape => return Ok(Action::Back),
            Up | Down | PageUp | PageDown | Home | End => {
                scroll(key, &mut self.row, height - 7);
                self.row = self.row.min(d.slots.len() - 1);
            }
            Enter if slot.item.is_some() => {
                self.panel = Panel::Test {
                    expected: false,
                    offset: 0,
                }
            }
            Char('?') => {
                self.dialog = Some(Overlay::new(
                    "Saved draft",
                    "Enter  Inspect test\nE  Edit test\nP  Propose or review checks\nF  Restore original test\n+  Add one test\nV  Validate pending tests\nK  Continue missing tests\nZ  Reconcile interrupted work\nC  Comparison mode\nS  Settings\nR  Run validated tests\nEsc  Main",
                ))
            }
            Char('z') if state.pending.is_some() => {
                let request = state.pending.unwrap();
                self.panel=Panel::Confirm(Change::Reconcile(request),Confirm::new("Check interrupted work?",
                    "Release only a stopped local worker’s unfinished slots. Keep every saved test. No trials will start.".into(),"Reconcile"))
            }
            _ if state.pending.is_some() => {
                self.error("Check the existing worker with Z before continuing.")
            }
            Char('s') => self.panel = Panel::Settings(0),
            Char('c') => {
                self.draft
                    .workload(next_mode(cfg.conditions), cfg.trials, cfg.workers);
                self.changed()
            }
            Char('e') if slot.item.is_some() => {
                self.panel = Panel::Edit(Box::new(Edit::new(
                    false,
                    &self.draft.rows()[self.row],
                    &self.pack,
                )))
            }
            Char('p') if slot.proposal.is_some() => {
                let p = slot.proposal.as_ref().unwrap();
                let text = format!(
                    "{}\n\nImprovements\n{}\n\nCancel declines these checks. Your test stays in the draft.",
                    p.checks.join("\n"),
                    p.improvements.join("\n")
                );
                self.panel = Panel::Confirm(
                    Change::Proposal,
                    Confirm::new("Review proposed checks", text, "Accept checks"),
                )
            }
            Char('r') => {
                let mut db = cli::history()?;
                let plan = db.plan_authored_workload(d.id, cfg, self.settings.clone())?;
                self.approve_job(&db, plan)?;
            }
            Char('k' | 'v' | 'p' | 'f' | '+') => {
                let db = cli::history()?;
                let plan = match key {
                    Char('k') if d.slots.iter().any(|s| s.item.is_none()) => {
                        db.plan_author_change(d.id, Operation::Create, 0)?
                    }
                    Char('+') => {
                        db.plan_author_change(d.id, Operation::Extend, d.slots.len() + 1)?
                    }
                    Char('p') => db.plan_author_change(d.id, Operation::ProposeChecks, n)?,
                    Char('f') => db.plan_author_change(d.id, Operation::Repair, n)?,
                    _ => db.plan_validation(d.id)?,
                };
                self.approve_job(&db, plan)?;
            }
            _ => {}
        }
        Ok(Action::Stay)
    }

    pub(in crate::ui) fn saved_id(&self) -> Option<ActivityId> {
        self.saved.as_ref().map(|s| s.draft.id)
    }
    pub(in crate::ui) fn browse_active(&mut self, key: KeyCode, height: usize) -> bool {
        if key == KeyCode::Escape && matches!(self.panel, Panel::List) && self.dialog.is_none() {
            return false;
        }
        if matches!(self.panel, Panel::Test { .. })
            || self.dialog.is_some()
            || matches!(
                key,
                KeyCode::Enter
                    | KeyCode::Up
                    | KeyCode::Down
                    | KeyCode::Home
                    | KeyCode::End
                    | KeyCode::PageUp
                    | KeyCode::PageDown
            )
        {
            let _ = self.key(key, height);
        }
        true
    }
}
