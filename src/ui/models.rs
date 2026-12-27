//! Changing a preference never sends a skill or signs a user in.
use super::{Screen, frame::Frame};
use mdbench::{
    author::discovery::{Choice, ENABLED},
    cli,
    report::Problem,
};
use opentui::input::KeyCode;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Purpose {
    First,
    Settings,
    Once,
}

pub(super) struct Picker {
    purpose: Purpose,
    selected: usize,
    checked: Option<Vec<Choice>>,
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
        }
    }
    pub fn draw(&self, frame: &mut Frame, saved: Option<Choice>) {
        frame.line(match self.purpose {
            Purpose::First => "Choose a model for new tests",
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
        let checked = self.checked.as_deref().unwrap_or_default();
        let needs = |m| (choice == m || choice == Choice::Both) && !checked.contains(&m);
        match (needs(Choice::Astra), needs(Choice::Neon)) {
            (true, true) => frame.line("Sign in with codex login and agy"),
            (true, false) => frame.line("Sign in separately with codex login"),
            (false, true) => frame.line("Open agy to sign in. Check agy models."),
            _ if saved.is_some() => frame.line("* Saved default"),
            _ => {}
        }
        frame.footer(match self.purpose {
            Purpose::Once => "Enter Once   C Check CLIs   Esc Back",
            Purpose::First | Purpose::Settings => "Enter Save   C Check CLIs   Esc Back",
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
        let n = Choice::ALL.len();
        match key {
            Escape => self.models = None,
            Up | BackTab => picker.selected = (picker.selected + n - 1) % n,
            Down | Tab => picker.selected = (picker.selected + 1) % n,
            Home => picker.selected = 0,
            End => picker.selected = n - 1,
            Char('c') => {
                let mut picker = self.models.take().unwrap();
                self.defer(move || {
                    picker.checked = Some(mdbench::author::discovery::connected());
                    Ok(Box::new(move |s| s.models = Some(picker)))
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
                    self.setup.once = Some(choice);
                } else {
                    self.defer(move || {
                        cli::history()?.set_authoring_model(choice)?;
                        Ok(Box::new(move |s| {
                            s.setup.saved = Some(choice);
                            s.setup.once = None;
                        }))
                    });
                }
            }
            _ => {}
        }
    }
}
