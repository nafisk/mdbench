//! Changing a preference never sends a skill or signs a user in.
use super::{Screen, frame::Frame};
use mdbench::{
    author::discovery::{Choice, ENABLED},
    cli,
    report::Problem,
};
use opentui::input::KeyCode;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Purpose {
    First,
    Start,
    Settings,
    Once,
}

pub(super) struct Picker {
    purpose: Purpose,
    selected: usize,
    checked: Option<Vec<Choice>>,
    checking: Option<Arc<AtomicBool>>,
}

impl Picker {
    pub fn new(purpose: Purpose, current: Option<Choice>) -> Self {
        let selected = Choice::ALL
            .iter()
            .position(|&m| Some(m) == current)
            .unwrap_or(0);
        Self {
            purpose,
            selected,
            checked: None,
            checking: None,
        }
    }
    pub fn draw(&self, frame: &mut Frame, saved: Option<Choice>) {
        frame.line(match self.purpose {
            Purpose::First | Purpose::Start => "Choose a model for new tests",
            Purpose::Settings => "Settings · Default model",
            Purpose::Once => "Model for this test set",
        });
        frame.line("");
        for (index, choice) in Choice::ALL.iter().enumerate() {
            let active = self.selected == index;
            let mark = if active { ">" } else { " " };
            let status = choice.status(self.checked.as_deref());
            let saved = if Some(*choice) == saved { "*" } else { "" };
            frame.pair(
                &format!("{mark}  {}{saved}", choice.label()),
                status,
                active,
            );
        }
        frame.line("");
        let choice = Choice::ALL[self.selected];
        frame.prose(choice.details(), &mut 0, 2);
        frame.line("");
        if let Some(stop) = &self.checking {
            frame.line(if stop.load(Ordering::Acquire) {
                "Stopping…"
            } else {
                "Checking CLIs…"
            });
            frame.footer("Esc Stop");
            return;
        }
        let checked = self.checked.as_deref().unwrap_or_default();
        let needs = |m| (choice == m || choice == Choice::Both) && !checked.contains(&m);
        if self.checked.is_some() && checked.is_empty() {
            frame.line("No client checks passed.");
        } else {
            match (needs(Choice::Astra), needs(Choice::Neon)) {
                (true, true) => frame.line("Sign in with codex login and agy"),
                (true, false) => frame.line("Sign in separately with codex login"),
                (false, true) => frame.line("Open agy to sign in. Check agy models."),
                _ => {}
            }
        }
        if saved.is_some() {
            frame.line("* Saved default");
        }
        frame.footer(match self.purpose {
            Purpose::Once => "Enter Once   C Check CLIs   Esc Back",
            Purpose::First | Purpose::Start | Purpose::Settings => {
                "Enter Save   C Check CLIs   Esc Back"
            }
        });
    }
}

impl Screen {
    pub fn select_model(&mut self, purpose: Purpose, current: Option<Choice>) {
        self.defer(move || {
            let picker = Picker::new(purpose, current);
            Ok(Box::new(move |s| s.models = Some(picker)))
        });
    }
    pub fn model_key(&mut self, key: KeyCode) {
        use KeyCode::*;
        let Some(picker) = self.models.as_mut() else {
            return;
        };
        if let Some(stop) = &picker.checking {
            if key == Escape {
                stop.store(true, Ordering::Release);
            }
            return;
        }
        let n = Choice::ALL.len();
        match key {
            Escape => self.models = None,
            Up | BackTab => picker.selected = (picker.selected + n - 1) % n,
            Down | Tab => picker.selected = (picker.selected + 1) % n,
            Home => picker.selected = 0,
            End => picker.selected = n - 1,
            Char('c') => {
                let stop = Arc::new(AtomicBool::new(false));
                picker.checking = Some(stop.clone());
                self.defer(move || {
                    let checked = mdbench::author::discovery::connected(&stop);
                    Ok(Box::new(move |s| {
                        if let Some(picker) = s.models.as_mut() {
                            picker.checking = None;
                            if !stop.load(Ordering::Acquire) {
                                picker.checked = Some(checked);
                            }
                        }
                    }))
                });
            }
            Enter => {
                let choice = Choice::ALL[picker.selected];
                if choice == Choice::Apple && !ENABLED {
                    self.error(Problem::invalid("model", choice.details()));
                    return;
                }
                let purpose = picker.purpose;
                self.models = None;
                if purpose == Purpose::Once {
                    self.setup.once = (self.setup.saved != Some(choice)).then_some(choice);
                } else {
                    self.defer(move || {
                        cli::history()?.set_authoring_model(choice)?;
                        Ok(Box::new(move |s| {
                            s.setup.saved = Some(choice);
                            s.setup.once = None;
                            if purpose == Purpose::Start
                                && s.setup.creates_skill_tests()
                                && let Some(skill) = s.setup.snapshot.clone()
                            {
                                s.propose_discovery(skill, s.setup.config.count, None, choice);
                            }
                        }))
                    });
                }
            }
            _ => {}
        }
    }
}
