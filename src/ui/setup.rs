use super::{
    editor::Editor,
    frame::{Confirm, Frame, Overlay},
    paths::Paths,
};
use mdbench::{
    identity::ActivityId,
    input::{self, Snapshot},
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
}

pub(super) struct Parent {
    pub id: ActivityId,
    pub number: i64,
    pub name: Option<String>,
    pub supplied: bool,
}

pub(super) struct Setup {
    pub parent: Option<Parent>,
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
            pending: None,
        };
        if supplied {
            this.capture();
        }
        this
    }

    pub fn navigation(&self) -> bool {
        self.pending.is_none()
            && self.dialog.is_none()
            && matches!(self.focus, Focus::Skill | Focus::Review)
    }

    pub fn editing(&self) -> bool {
        matches!(self.focus, Focus::File | Focus::Paste)
    }

    pub fn put(&mut self, text: &str) {
        if self.dialog.is_some() || self.pending.is_some() {
            return;
        }
        self.choices.clear();
        let inserted = match self.focus {
            Focus::File => self.path.insert(text),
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
            Focus::Skill | Focus::Review => match key {
                Escape => return true,
                Char('b') => {
                    self.error = None;
                    self.focus = Focus::Paste;
                }
                Char('i') => self.inspect(),
                Char('?') => {
                    self.dialog = Some(Overlay::new(
                        "Choose a skill",
                        "Enter  Edit the file or folder\nTab    Complete a path\nB      Paste instructions\nI      Inspect the reviewed copy\nF2     Toggle Vim while pasting\nEsc    Leave editing, then go back",
                    ))
                }
                Tab | BackTab | Up | Down if self.snapshot.is_some() => {
                    self.focus = if self.focus == Focus::Skill {
                        Focus::Review
                    } else {
                        Focus::Skill
                    }
                }
                Enter if self.focus == Focus::Review => self.inspect(),
                Enter => {
                    self.error = None;
                    self.focus = Focus::File;
                    self.path.selected = true;
                }
                _ => {}
            },
        }
        false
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
            Focus::Skill | Focus::Review => {
                let path = match &self.snapshot {
                    Some(_) => self.selected_path.as_deref().unwrap_or("Pasted text"),
                    None => &self.path.text,
                };
                f.choice(
                    self.focus == Focus::Skill,
                    &format!("Skill  {}", f.path(path, f.width - 11)),
                );
                if let Some(s) = &self.snapshot {
                    f.line(&format!("   Reviewed   {}", label(s)));
                    f.line("");
                    f.choice(self.focus == Focus::Review, "Inspect skill");
                }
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
        if let Some(error) = &self.error {
            f.line("");
            f.prose(error, &mut 0, 2);
        }
        f.footer(footer);
    }
}

#[cfg(test)]
mod tests;
