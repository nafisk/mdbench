//! One editable list. Inspection, edits and settings never dispatch work.
use super::{
    editor::Editor,
    frame::{Confirm, Frame, Overlay, scroll},
    plan::{self, Approval, Approved},
    reader::Brief,
    setup::{Setup, mode, next_mode, next_source},
};
use mdbench::{
    cli,
    draft::{self, Conditions, Custom, Draft},
    identity::Digest,
    input::Skill,
    judge,
    pack::Pack,
    plan::Preview,
    policy::Settings,
    report::{Problem, Result},
    run::Replay,
    store::Store,
};
use opentui::input::KeyCode;

pub(super) enum Action {
    Stay,
    Back,
    Launch(Approved),
}

enum Change {
    Reconcile(Digest),
    Proposal,
    Shrink(usize, Vec<String>),
    Remove,
    Source(Option<String>),
    Discard,
}
enum Entry {
    Count,
    Trials,
    Workers,
    Settings,
    Replace,
}

mod draw;
mod edit;
mod generated;
use edit::Edit;
#[cfg(test)]
mod tests;

enum Panel {
    List,
    Test { expected: bool, offset: usize },
    Settings(usize),
    Entry(Entry, Editor),
    Edit(Box<Edit>),
    Confirm(Change, Confirm),
    Approve(Box<Approval>),
}

pub(super) struct Review {
    draft: Draft,
    saved: Option<generated::Saved>,
    pack: Pack,
    skill: Skill,
    settings: Settings,
    plan: Option<Digest>,
    frozen: bool,
    panel: Panel,
    pub row: usize,
    first: usize,
    dialog: Option<Overlay>,
}

fn defaults(pack: &Pack) -> Settings {
    if pack.manifest().source == judge::SOURCE {
        judge::defaults()
    } else {
        Settings::default()
    }
}

impl Review {
    pub fn open(setup: &Setup) -> Result<Self> {
        let mut db = cli::history()?;
        if let Some(parent) = &setup.parent {
            let snapshot = setup
                .snapshot
                .clone()
                .ok_or_else(|| Problem::invalid("skill", "Choose a skill first."))?;
            let plan = db.plan_replay(
                parent.id,
                Replay::NewVersion {
                    snapshot,
                    accept_name_change: true,
                },
            )?;
            return Self::saved(&db, plan);
        }
        let (draft, pack) = cli::select_tests(&mut db, setup.config.clone(), None)?;
        let skill = setup
            .snapshot
            .clone()
            .map_or(Skill::NoSkill, Skill::Reviewed);
        Ok(Self::new(draft, pack, skill))
    }

    pub fn saved(db: &Store, plan: Digest) -> Result<Self> {
        let r = db.review(plan)?;
        let draft = db.draft(r.draft, Some(r.candidate.draft_revision()))?;
        let pack = db
            .pinned_pack(draft.source().revision, None)
            .map_err(|_| Problem::failed("Restore the reviewed pack."))?;
        let mut view = Self::new(draft, pack, Skill::NoSkill);
        view.settings = r.settings;
        view.plan = Some(plan);
        view.frozen = true;
        Ok(view)
    }

    fn new(draft: Draft, pack: Pack, skill: Skill) -> Self {
        Self {
            draft,
            saved: None,
            settings: defaults(&pack),
            pack,
            skill,
            plan: None,
            frozen: false,
            panel: Panel::List,
            row: 0,
            first: 0,
            dialog: None,
        }
    }

    fn changed(&mut self) {
        self.plan = None;
        self.row = self.row.min(self.draft.rows().len() - 1);
        self.panel = Panel::List;
    }

    fn error(&mut self, message: impl Into<String>) {
        self.dialog = Some(Overlay::new("Review tests", message));
    }

    fn resize(&mut self, count: usize, confirmed: &[String]) {
        match self.draft.resize(
            count,
            &confirmed.iter().map(String::as_str).collect::<Vec<_>>(),
        ) {
            Ok(()) => self.changed(),
            Err(draft::Error::ConfirmRemoval(ids)) => {
                let names = self
                    .draft
                    .rows()
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| ids.contains(&r.id))
                    .map(|(i, r)| format!("{:02}  {}", i + 1, r.title))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.panel = Panel::Confirm(
                    Change::Shrink(count, ids),
                    Confirm::new("Remove edited tests?", names, "Remove listed tests"),
                );
            }
            Err(draft::Error::Available(n)) => self.error(format!(
                "Only {n} tests available. Reduce the count or use P to choose another pack."
            )),
            Err(_) => self.error("Use a positive count allowed by this selection."),
        }
    }

    fn change(&mut self, change: Change) -> Result<Action> {
        self.panel = Panel::List;
        match change {
            Change::Shrink(n, ids) => self.resize(n, &ids),
            Change::Remove => {
                let id = self.draft.rows()[self.row].id.clone();
                if self.draft.remove(&id).is_ok() {
                    self.changed();
                } else {
                    self.error("Keep the minimum number of tests.");
                }
            }
            Change::Source(source) => {
                let mut config = self.draft.setup().clone();
                config.source = source;
                config.split = None;
                config.pin = None;
                if config.source.is_none() && config.conditions == Conditions::WithoutSkill {
                    return Err(Problem::invalid(
                        "source",
                        "Select a pack for a no-skill evaluation.",
                    ));
                }
                let (draft, pack) = cli::select_tests(&mut cli::history()?, config, None)?;
                self.draft = draft;
                self.settings = defaults(&pack);
                self.pack = pack;
                self.changed();
            }
            Change::Proposal => return self.proposal(true),
            Change::Reconcile(target) => return self.resolve(target),
            Change::Discard => return Ok(Action::Back),
        }
        Ok(Action::Stay)
    }

    fn editor(&mut self) -> Option<&mut Editor> {
        if self.dialog.is_some() {
            return None;
        }
        match &mut self.panel {
            Panel::Entry(_, e) => Some(e),
            Panel::Edit(form) => form.fields.get_mut(form.index),
            _ => None,
        }
    }

    pub fn editing(&mut self) -> bool {
        self.editor().is_some()
    }

    pub fn put(&mut self, text: &str) {
        if self.editor().is_some_and(|e| !e.insert(text)) {
            self.error("Text too long.");
        }
    }

    fn entry(&mut self, field: Entry, text: String) -> Result<()> {
        let cfg = self.draft.setup();
        match field {
            Entry::Settings => self.settings = cli::read_settings(&text)?,
            Entry::Replace => {
                self.draft
                    .replace(&self.draft.rows()[self.row].id.clone(), &text)
                    .map_err(|_| {
                        Problem::invalid("case", "Choose an unused case ID from this pack.")
                    })?;
            }
            Entry::Workers if text == "auto" => {
                self.draft.workload(cfg.conditions, cfg.trials, None)
            }
            _ => {
                let value = std::num::NonZeroUsize::new(draft::count(&text).unwrap_or(0))
                    .ok_or_else(|| Problem::invalid("count", "Enter a positive whole number."))?;
                match field {
                    Entry::Count => {
                        self.resize(value.get(), &[]);
                        return Ok(());
                    }
                    Entry::Trials => self.draft.workload(cfg.conditions, value, cfg.workers),
                    Entry::Workers => self.draft.workload(cfg.conditions, cfg.trials, Some(value)),
                    _ => unreachable!(),
                }
            }
        }
        self.changed();
        Ok(())
    }

    fn preview(&self) -> String {
        let cfg = self.draft.setup();
        let cases = self.draft.rows().len();
        let conditions = if cfg.conditions == Conditions::Compare {
            2
        } else {
            1
        };
        let total = cases
            .checked_mul(conditions)
            .and_then(|n| n.checked_mul(cfg.trials.get()));
        format!(
            "{cases} × {conditions} × {} = {} trials",
            cfg.trials,
            total.map_or("too many".into(), |n| n.to_string())
        )
    }

    fn details(&self) -> String {
        let src = self.draft.source();
        let cfg = self.draft.setup();
        let workers = cfg.workers.map_or("Auto".to_owned(), |n| n.to_string());
        format!(
            "{} · {}\n{:?} · {:?}\n{}\n\n{}\nTests × conditions × repetitions\n{}\nWorkers  {workers}\n\nOnly local simulation is available\nNo external calls\nTen-point rubric\n\n{}",
            src.name,
            src.release,
            src.track,
            self.draft.label(),
            src.revision,
            mode(cfg.conditions),
            self.preview(),
            plan::settings(&self.settings)
        )
    }

    fn run(&mut self) -> Result<Action> {
        if self.draft.rows().iter().any(|r| r.custom.is_some()) {
            self.error("Edited tests need reviewed checks and fresh validation. The recorded runner only covers unchanged tests.");
            return Ok(Action::Stay);
        }
        let mut db = cli::history()?;
        let plan = if let Some(id) = self.plan {
            id
        } else {
            let preview = Preview {
                capabilities: cli::capabilities(&self.pack),
                ..Preview::default()
            };
            let digest = db.save_plan(
                plan::id()?,
                &self.draft,
                &self.pack,
                if self.draft.setup().conditions == Conditions::WithoutSkill {
                    &Skill::NoSkill
                } else {
                    &self.skill
                },
                &preview,
                self.settings.clone(),
            )?;
            self.plan = Some(digest);
            digest
        };
        let approval = Approval::review(&db, plan)?;
        if approval.covered() {
            return Ok(Action::Launch(approval.accept()?));
        }
        self.panel = Panel::Approve(Box::new(approval));
        Ok(Action::Stay)
    }

    pub fn needs_store(&self, key: KeyCode) -> bool {
        use KeyCode::*;
        self.dialog.is_none()
            && matches!(
                (&self.panel, key),
                (Panel::List, Char('p' | 'r' | 'g' | 'v' | 'f' | '+' | 'k'))
                    | (
                        Panel::Confirm(Change::Proposal | Change::Reconcile(_), _) | Panel::Edit(_),
                        Enter
                    )
                    | (
                        Panel::Approve(_)
                            | Panel::Confirm(Change::Source(_), _)
                            | Panel::Entry(Entry::Settings, _),
                        Enter
                    )
            )
    }

    pub fn key(&mut self, key: KeyCode, height: usize) -> Result<Action> {
        use KeyCode::*;
        if let Some(dialog) = &mut self.dialog {
            if dialog.key(key, height) {
                self.dialog = None;
            }
            return Ok(Action::Stay);
        }
        if self.saved.is_some() && matches!(self.panel, Panel::List) {
            return self.saved_key(key, height);
        }
        let cfg = self.draft.setup();
        let item = &self.draft.rows()[self.row];
        match &mut self.panel {
            Panel::Approve(a) => {
                if let Some(yes) = a.dialog.key(key, height) {
                    let Panel::Approve(a) = std::mem::replace(&mut self.panel, Panel::List) else {
                        unreachable!()
                    };
                    if yes {
                        return Ok(Action::Launch(a.accept()?));
                    }
                }
            }
            Panel::Confirm(_, prompt) => {
                if let Some(yes) = prompt.key(key, height) {
                    let Panel::Confirm(change, _) = std::mem::replace(&mut self.panel, Panel::List)
                    else {
                        unreachable!()
                    };
                    if matches!(change, Change::Proposal) && key == Enter {
                        return self.proposal(yes);
                    }
                    if yes {
                        return self.change(change);
                    }
                }
            }
            Panel::Entry(_, e) => match key {
                Escape => self.panel = Panel::List,
                Enter => {
                    let Panel::Entry(field, e) = std::mem::replace(&mut self.panel, Panel::List)
                    else {
                        unreachable!()
                    };
                    self.entry(field, e.text)?;
                }
                _ => {
                    e.key(key);
                }
            },
            Panel::Edit(form) => match key {
                Escape => self.panel = Panel::List,
                Tab | BackTab => form.index = (form.index + if key == Tab { 1 } else { 5 }) % 6,
                Enter if form.index == 5 => {
                    if self.saved.is_some() {
                        let content = form.content();
                        return self.save_item(content);
                    }
                    let result = if form.adding {
                        let name = format!("Custom {}", self.draft.revision());
                        self.draft.add(&name, form.content())
                    } else {
                        self.draft.edit(&item.id.clone(), form.content())
                    };
                    if result.is_err() {
                        self.error("Provide an assignment and setup. Remove protected text.");
                    } else {
                        if form.adding {
                            self.row = self.draft.rows().len() - 1;
                        }
                        self.changed();
                    }
                }
                _ => {
                    if let Some(e) = form.fields.get_mut(form.index) {
                        e.key(key);
                    }
                }
            },
            Panel::Test { expected, offset } => match key {
                Escape => self.panel = Panel::List,
                Char('t' | 'e') => {
                    *expected = key == Char('e');
                    *offset = 0;
                }
                Left | Right => {
                    let next = if key == Left {
                        self.row.saturating_sub(1)
                    } else {
                        (self.row + 1).min(self.draft.rows().len() - 1)
                    };
                    if self
                        .saved
                        .as_ref()
                        .is_none_or(|s| s.draft.slots[next].item.is_some())
                    {
                        self.row = next;
                    }
                    *offset = 0;
                }
                Char(n @ '1'..='9') if !*expected => {
                    let brief = Brief::new(item, Some(&self.pack));
                    if let Some((name, body)) = brief.sources.get(n as usize - '1' as usize) {
                        self.dialog = Some(Overlay::new(format!("Source {n}  {name}"), *body));
                    }
                }
                _ => scroll(key, offset, height - 6),
            },
            Panel::Settings(offset) => match key {
                Escape => self.panel = Panel::List,
                Char('t') if !self.frozen => {
                    self.panel = Panel::Entry(Entry::Trials, Editor::new(cfg.trials.to_string()))
                }
                Char('w') if !self.frozen => {
                    self.panel = Panel::Entry(
                        Entry::Workers,
                        Editor::new(cfg.workers.map_or("auto".into(), |n| n.to_string())),
                    )
                }
                Char('l') if !self.frozen => {
                    self.panel = Panel::Entry(Entry::Settings, Editor::default())
                }
                _ => scroll(key, offset, height - 5),
            },
            Panel::List => match key {
                Escape if self.draft.rows().iter().any(|r| r.custom.is_some()) => {
                    self.panel = Panel::Confirm(
                        Change::Discard,
                        Confirm::new(
                            "Discard edits?",
                            "Leaving this draft removes your local edits.".into(),
                            "Discard and go back",
                        ),
                    )
                }
                Escape => return Ok(Action::Back),
                Enter => {
                    self.panel = Panel::Test {
                        expected: false,
                        offset: 0,
                    }
                }
                Char('s') => self.panel = Panel::Settings(0),
                Char('r') => return self.run(),
                Char('?') => {
                    self.dialog = Some(Overlay::new(
                        "Review tests",
                        if self.frozen {
                            "Enter  Test\nS  Frozen plan\nR  Run\nEsc  Back"
                        } else {
                            "G  Create recorded draft\nEnter  Test and Expected\nTab  Enter count\n+/-  Change count\nC  Compare mode\nP  Change pack\nA  Add\nE  Edit\nD  Remove\nX  Replace by case ID\nS  Settings\nR  Run\nEsc  Back"
                        },
                    ))
                }
                Up | Down | PageUp | PageDown | Home | End => {
                    scroll(key, &mut self.row, height - 7);
                    self.row = self.row.min(self.draft.rows().len() - 1);
                }
                _ if self.frozen => {}
                Char('g') => return self.generate(),
                Tab => self.panel = Panel::Entry(Entry::Count, Editor::new(cfg.count.to_string())),
                Char('+' | '-') => self.resize(
                    if key == Char('+') {
                        cfg.count.saturating_add(1)
                    } else {
                        cfg.count - 1
                    },
                    &[],
                ),
                Char('c') => {
                    let next = next_mode(cfg.conditions);
                    if next != Conditions::WithoutSkill && matches!(self.skill, Skill::NoSkill) {
                        self.error("Return to setup to select a skill.");
                    } else {
                        self.draft.workload(next, cfg.trials, cfg.workers);
                        self.changed();
                    }
                }
                Char('p') => {
                    let next = next_source(&Some(self.draft.source().name.clone()));
                    let body = format!(
                        "Switch to {}? This replaces the selection and resets stage settings.",
                        next.as_deref().unwrap_or("Auto")
                    );
                    self.panel = Panel::Confirm(
                        Change::Source(next),
                        Confirm::new("Change pack", body, "Switch pack"),
                    );
                }
                Char('d') => {
                    self.panel = Panel::Confirm(
                        Change::Remove,
                        Confirm::new("Remove test?", item.title.clone(), "Remove"),
                    )
                }
                Char('e' | 'a') => {
                    self.panel =
                        Panel::Edit(Box::new(Edit::new(key == Char('a'), item, &self.pack)))
                }
                Char('x') => self.panel = Panel::Entry(Entry::Replace, Editor::default()),
                _ => {}
            },
        }
        Ok(Action::Stay)
    }
}
