use super::{
    editor::Editor,
    frame::{Confirm, Frame, Overlay},
    paths::Paths,
};
use mdbench::{
    author::discovery,
    cli,
    draft::{self, Conditions},
    identity::ActivityId,
    input::{self, Snapshot},
    judge,
    run::declared_name,
};
use opentui::input::KeyCode;

#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Skill,
    File,
    Paste,
    Use,
    Vim,
    Review,
    Count,
    Source,
    Mode,
    Model,
    Number,
}

pub(super) struct Parent {
    pub id: ActivityId,
    pub number: i64,
    pub name: Option<String>,
    pub supplied: bool,
}

pub(super) struct Setup {
    pub parent: Option<Parent>,
    pub config: draft::Setup,
    number: Editor,
    pub requested: bool,
    pub saved: Option<discovery::Choice>,
    pub once: Option<discovery::Choice>,
    offer_models: bool,
    pub snapshot: Option<Snapshot>,
    pub path: Editor,
    pub selected_path: Option<String>,
    paths: Paths,
    paste: Editor,
    focus: Focus,
    choices: Vec<String>,
    index: usize,
    pending: Option<(Snapshot, Confirm)>,
    error: Option<String>,
    pub dialog: Option<Overlay>,
}

impl Default for Setup {
    fn default() -> Self {
        Self::new(Paths::default(), None, None)
    }
}

fn label(snapshot: &Snapshot) -> &str {
    declared_name(snapshot.markdown()).unwrap_or_else(|| snapshot.source().unwrap_or("Pasted text"))
}

impl Setup {
    pub fn new(paths: Paths, path: Option<String>, parent: Option<Parent>) -> Self {
        let supplied = path.is_some();
        let mut this = Self {
            path: Editor::new(path.unwrap_or_else(|| paths.initial())),
            paths,
            parent,
            snapshot: None,
            selected_path: None,
            paste: Editor::default(),
            focus: Focus::Skill,
            choices: vec![],
            index: 0,
            error: None,
            dialog: None,
            config: draft::Setup::default(),
            number: Editor::default(),
            requested: false,
            saved: None,
            once: None,
            offer_models: discovery::ENABLED
                || discovery::installed(discovery::Choice::Astra)
                || discovery::installed(discovery::Choice::Neon),
            pending: None,
        };
        if supplied {
            this.capture();
        }
        this
    }

    pub fn changes_pack(&self, key: KeyCode) -> bool {
        use KeyCode::*;
        self.navigation()
            && self.parent.is_none()
            && (key == Char('p')
                || self.focus == Focus::Source && matches!(key, Enter | Left | Right))
    }

    pub fn navigation(&self) -> bool {
        self.pending.is_none()
            && self.dialog.is_none()
            && matches!(
                self.focus,
                Focus::Skill
                    | Focus::Review
                    | Focus::Source
                    | Focus::Mode
                    | Focus::Model
                    | Focus::Count
            )
    }

    pub fn opens_model(&self, key: KeyCode) -> bool {
        self.fresh()
            && (key == KeyCode::Char('m') || (key == KeyCode::Enter && self.focus == Focus::Model))
    }

    pub fn editing(&self) -> bool {
        matches!(self.focus, Focus::File | Focus::Paste | Focus::Number)
    }

    pub fn put(&mut self, text: &str) {
        if self.dialog.is_some() || self.pending.is_some() {
            return;
        }
        self.choices.clear();
        let inserted = match self.focus {
            Focus::File => self.path.insert(text),
            Focus::Number => self.number.insert(text),
            Focus::Paste if !self.paste.normal => self.paste.insert(text),
            _ => return,
        };
        self.error = (!inserted).then(|| input::Error::TooLarge.to_string());
    }

    fn capture(&mut self) {
        self.choices.clear();
        match self.paths.capture(&self.path.text) {
            Ok(snapshot) => self.review(snapshot),
            Err(e) => {
                self.focus = Focus::Skill;
                self.error = Some(e.to_string());
            }
        }
    }

    fn review(&mut self, snapshot: Snapshot) {
        self.error = None;
        if let Some(parent) = &self.parent
            && parent.supplied
            && parent.name.as_deref() != declared_name(snapshot.markdown())
        {
            let old = parent.name.as_deref().unwrap_or("(unnamed)");
            let new = declared_name(snapshot.markdown()).unwrap_or("(unnamed)");
            let prompt = Confirm::new(
                "Skill name changed",
                format!("From  {old}\nTo    {new}"),
                "Use this version",
            );
            self.pending = Some((snapshot, prompt));
            self.focus = Focus::Skill;
        } else {
            self.select(snapshot);
        }
    }

    fn select(&mut self, snapshot: Snapshot) {
        self.selected_path = snapshot.source().map(|_| self.path.text.clone());
        self.snapshot = Some(snapshot);
        self.focus = Focus::Review;
        self.error = None;
    }

    fn inspect(&mut self) {
        if let Some(s) = &self.snapshot {
            let mut body = format!(
                "{}\n\n{}",
                s.source().unwrap_or("Pasted text"),
                s.markdown()
            );
            for (file, text) in s.files() {
                body.push_str(&format!("\n\n{file}\n\n{text}"));
            }
            self.dialog = Some(Overlay::new("Reviewed skill", body));
        } else {
            self.error = Some("Choose a skill or paste text first.".into());
        }
    }

    fn file_key(&mut self, key: KeyCode) {
        use KeyCode::*;
        self.error = None;
        match key {
            Escape if !self.choices.is_empty() => self.choices.clear(),
            Escape => {
                self.choices.clear();
                self.focus = Focus::Skill;
            }
            Tab if self.choices.is_empty() => match self.paths.complete(&self.path.text) {
                Ok(names) if names.is_empty() => {
                    self.error = Some("No matches. Edit the path.".into())
                }
                Ok(mut names) if names.len() == 1 => {
                    self.path = Editor::new(names.remove(0));
                    self.path.selected = false;
                }
                Ok(names) => {
                    self.choices = names;
                    self.index = 0;
                }
                Err(err) => self.error = Some(err.to_string()),
            },
            Tab | Down if !self.choices.is_empty() => {
                self.index = (self.index + 1) % self.choices.len()
            }
            BackTab | Up if !self.choices.is_empty() => {
                self.index = (self.index + self.choices.len() - 1) % self.choices.len()
            }
            Enter => {
                if let Some(path) = self.choices.get(self.index) {
                    self.path = Editor::new(path.clone());
                }
                self.capture();
            }
            _ => {
                self.choices.clear();
                if !self.path.key(key) {
                    self.error = Some(input::Error::TooLarge.to_string());
                }
            }
        }
    }

    fn paste_key(&mut self, key: KeyCode) {
        use KeyCode::*;
        self.error = None;
        match key {
            F(2) => self.paste.toggle(),
            Escape if self.focus == Focus::Paste && self.paste.vim && !self.paste.normal => {
                self.paste.normal = true
            }
            Escape => self.focus = Focus::Skill,
            Tab | BackTab => {
                let fields = [Focus::Paste, Focus::Use, Focus::Vim];
                let index = fields.iter().position(|f| *f == self.focus).unwrap();
                self.focus = fields[(index + if key == Tab { 1 } else { 2 }) % 3];
            }
            Enter if self.focus == Focus::Use => {
                match Snapshot::paste(self.paste.text.as_bytes()) {
                    Ok(snapshot) => self.review(snapshot),
                    Err(e) => {
                        self.error = Some(e.to_string());
                        self.focus = Focus::Paste;
                    }
                }
            }
            Enter if self.focus == Focus::Vim => self.paste.toggle(),
            _ if self.focus == Focus::Paste => {
                self.error = (!self.paste.key(key)).then(|| input::Error::TooLarge.to_string());
            }
            _ => {}
        }
    }

    /// Return to the underlying view only from navigation.
    pub fn key(&mut self, key: KeyCode, height: usize) -> bool {
        use KeyCode::*;
        if let Some(dialog) = &mut self.dialog {
            if dialog.key(key, height) {
                self.dialog = None;
            }
            return false;
        }
        if let Some((_, dialog)) = &mut self.pending {
            if let Some(yes) = dialog.key(key, height) {
                let (snapshot, _) = self.pending.take().unwrap();
                if yes {
                    self.select(snapshot);
                }
            }
            return false;
        }
        match self.focus {
            Focus::File => self.file_key(key),
            Focus::Paste | Focus::Vim | Focus::Use => self.paste_key(key),
            Focus::Number => match key {
                Escape => {
                    self.focus = Focus::Count;
                    self.error = None;
                }
                Enter => match draft::count(&self.number.text) {
                    Ok(count) if self.creates_skill_tests() && count > discovery::MAX_TESTS => {
                        self.error = Some("Choose 1 to 12 skill tests.".into());
                    }
                    Ok(count) => {
                        self.config.count = count;
                        self.focus = Focus::Count;
                        self.error = None;
                    }
                    Err(_) => self.error = Some("Use a positive whole number.".into()),
                },
                other => {
                    self.number.key(other);
                }
            },
            _ => match key {
                Escape => return true,
                Char('b') => {
                    self.error = None;
                    self.focus = Focus::Paste;
                }
                Char('i') => self.inspect(),
                Char('?') => {
                    let mut help = String::from(
                        "Enter  Edit file or selection\nB  Paste instructions\nI  Inspect reviewed copy\nTab  Next control",
                    );
                    if self.parent.is_none() {
                        help.push_str("\nP  Change benchmark\nS  Default model\nC  Change comparison\n+/-  Test count");
                        if self.fresh() {
                            help.push_str("\nM  Model for this draft");
                        }
                    }
                    help.push_str("\nEsc  Go back");
                    self.dialog = Some(Overlay::new("Choose a skill", help))
                }
                Tab | BackTab | Up | Down => {
                    let fields = if self.parent.is_some() {
                        &[Focus::Skill, Focus::Review][..]
                    } else if self.fresh() {
                        &[
                            Focus::Skill,
                            Focus::Source,
                            Focus::Count,
                            Focus::Mode,
                            Focus::Model,
                            Focus::Review,
                        ][..]
                    } else {
                        &[
                            Focus::Skill,
                            Focus::Source,
                            Focus::Count,
                            Focus::Mode,
                            Focus::Review,
                        ][..]
                    };
                    let i = fields.iter().position(|f| *f == self.focus).unwrap();
                    self.focus = fields[(i + if matches!(key, Up | BackTab) {
                        fields.len() - 1
                    } else {
                        1
                    }) % fields.len()];
                }
                Enter if self.focus == Focus::Review => {
                    if self.config.conditions != Conditions::WithoutSkill && self.snapshot.is_none()
                    {
                        self.error = Some("Choose a skill or paste text first.".into());
                    } else if self.config.conditions == Conditions::WithoutSkill
                        && self.config.source.is_none()
                    {
                        self.error = Some("Choose a benchmark with P first.".into());
                    } else if self.skill_warning().is_some() {
                        self.error = None;
                    } else {
                        self.requested = true;
                    }
                }
                Enter if self.focus == Focus::Skill => {
                    self.focus = Focus::File;
                    self.error = None;
                    self.path.selected = true;
                }
                _ if self.parent.is_some() => {}
                Char('p') => self.source(),
                Enter | Left | Right if self.focus == Focus::Source => self.source(),
                Char('c') => self.compare(),
                Enter | Left | Right if self.focus == Focus::Mode => self.compare(),
                Char('+') => self.increase(),
                Char('-') => self.config.count = self.config.count.saturating_sub(1).max(1),
                Right if self.focus == Focus::Count => self.increase(),
                Left if self.focus == Focus::Count => {
                    self.config.count = self.config.count.saturating_sub(1).max(1)
                }
                Char('0'..='9') | Enter if self.focus == Focus::Count => {
                    self.number = Editor::new(self.config.count.to_string());
                    if key != Enter {
                        self.number.key(key);
                    }
                    self.focus = Focus::Number;
                }
                _ => {}
            },
        }
        false
    }

    fn increase(&mut self) {
        if !self.creates_skill_tests() || self.config.count < discovery::MAX_TESTS {
            self.config.count = self.config.count.saturating_add(1);
        }
    }

    fn skill_warning(&self) -> Option<&'static str> {
        if !self.creates_skill_tests() {
            return None;
        }
        if self
            .snapshot
            .as_ref()
            .is_some_and(|s| !s.files().is_empty())
        {
            return Some("Choose just SKILL.md or press P for a recorded pack.");
        }
        (self.config.count > discovery::MAX_TESTS).then_some("Choose 1 to 12 skill tests.")
    }

    pub fn choice(&self) -> discovery::Choice {
        self.once.or(self.saved).unwrap_or(if self.offer_models {
            discovery::Choice::Both
        } else {
            discovery::Choice::Recorded
        })
    }

    pub fn fresh(&self) -> bool {
        self.parent.is_none()
            && self.config.source.is_none()
            && self.config.conditions == Conditions::Skill
    }

    pub fn creates_skill_tests(&self) -> bool {
        self.fresh() && self.choice() != discovery::Choice::Recorded
    }

    fn source(&mut self) {
        self.config.source = next_source(&self.config.source);
        self.focus = Focus::Source;
        self.error = None;
    }

    fn compare(&mut self) {
        self.config.conditions = next_mode(self.config.conditions);
        self.focus = Focus::Mode;
        self.error = None;
    }

    pub fn draw(&mut self, f: &mut Frame) {
        if let Some(dialog) = &mut self.dialog {
            dialog.draw(f);
            return;
        }
        if let Some((_, dialog)) = &mut self.pending {
            dialog.draw(f);
            return;
        }
        if let Some(parent) = &self.parent {
            f.pair("New version", &format!("From #{}", parent.number), false);
        } else {
            f.pair("New evaluation", "? Help", false);
        }
        f.line("");
        let footer = match self.focus {
            Focus::Number => {
                f.line("Number of tests");
                f.editor(&self.number.text, self.number.cursor, 1);
                "Enter Apply    Esc Back"
            }
            Focus::Skill
            | Focus::Review
            | Focus::Count
            | Focus::Source
            | Focus::Mode
            | Focus::Model => {
                let path = match &self.snapshot {
                    Some(_) => self.selected_path.as_deref().unwrap_or("Pasted text"),
                    None => &self.path.text,
                };
                f.choice(
                    self.focus == Focus::Skill,
                    &format!("Skill  {}", f.path(path, f.width - 11)),
                );
                if let Some(s) = &self.snapshot {
                    if label(s) == path {
                        f.line("   Reviewed");
                    } else {
                        f.line(&format!("   Reviewed   {}", label(s)));
                    }
                }
                if self.parent.is_none() {
                    let default_pack = if self.creates_skill_tests() {
                        "From skill"
                    } else {
                        "Auto · recorded"
                    };
                    let name = self.config.source.as_deref().unwrap_or(default_pack);
                    f.choice(self.focus == Focus::Source, &format!("Pack   {name}"));
                    f.choice(
                        self.focus == Focus::Count,
                        &format!("Tests  -  {}  +", self.config.count),
                    );
                    f.choice(
                        self.focus == Focus::Mode,
                        &format!("Mode   {}", mode(self.config.conditions)),
                    );
                }
                if self.fresh() {
                    let choice = if self.once.is_none() && self.saved.is_none() {
                        "Choose model"
                    } else {
                        self.choice().label()
                    };
                    let active = self.focus == Focus::Model;
                    let mark = if active { ">" } else { " " };
                    f.pair(
                        &format!("{mark}  M  {choice}"),
                        if self.once.is_some() {
                            "This time"
                        } else {
                            "S Settings"
                        },
                        active,
                    );
                } else {
                    f.line("");
                }
                f.choice(
                    self.focus == Focus::Review,
                    if self.parent.is_some() {
                        "Review version"
                    } else if self.creates_skill_tests() {
                        "Create tests"
                    } else {
                        "Review tests"
                    },
                );
                if self.snapshot.is_some() {
                    "Enter Select   B Paste   I Inspect"
                } else {
                    "Enter File    B Paste    Esc Main"
                }
            }
            Focus::File => {
                f.line(if self.path.selected {
                    "File or folder   All selected"
                } else {
                    "File or folder"
                });
                f.editor(&self.path.text, self.path.cursor, 1);
                f.line("");
                let available = f.height - 9;
                let start = (self.index + 1).saturating_sub(available);
                for (i, name) in self.choices.iter().enumerate().skip(start).take(available) {
                    f.choice(i == self.index, &f.path(name, f.width - 5));
                }
                "Tab Complete   Enter Use   Esc Back"
            }
            Focus::Paste | Focus::Use | Focus::Vim => {
                let mode = if !self.paste.vim {
                    "Off"
                } else if self.paste.normal {
                    "Normal"
                } else {
                    "Insert"
                };
                f.pair("Paste instructions", &format!("Vim {mode}"), false);
                f.editor(&self.paste.text, self.paste.cursor, f.height - 10);
                f.line("");
                f.choice(self.focus == Focus::Use, "Use text");
                f.choice(self.focus == Focus::Vim, "Toggle Vim   F2");
                if self.paste.normal {
                    "hjkl Move  i/a Insert  x Delete  Esc"
                } else {
                    "Tab Next   F2 Vim   Esc Back"
                }
            }
        };
        if let Some(error) = self.error.as_deref().or_else(|| self.skill_warning()) {
            f.line("");
            f.prose(error, &mut 0, 2);
        }
        f.footer(footer);
    }
}

#[cfg(test)]
mod tests;

pub(super) fn next_mode(mode: Conditions) -> Conditions {
    match mode {
        Conditions::Skill => Conditions::Compare,
        Conditions::Compare => Conditions::WithoutSkill,
        Conditions::WithoutSkill => Conditions::Skill,
    }
}
pub(super) fn mode(mode: Conditions) -> &'static str {
    match mode {
        Conditions::Skill => "Skill only",
        Conditions::Compare => "Skill vs no skill",
        Conditions::WithoutSkill => "Without skill",
    }
}

pub(super) fn next_source(source: &Option<String>) -> Option<String> {
    let mut sources = vec![
        None,
        Some(cli::BUILTIN.to_string()),
        Some(judge::SOURCE.to_string()),
    ];
    if let Ok(db) = cli::history()
        && let Ok(installed) = db.installed()
    {
        for pack in installed {
            let source = Some(pack.source);
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
    }
    let current = sources.iter().position(|s| s == source).unwrap_or(0);
    sources[(current + 1) % sources.len()].clone()
}
