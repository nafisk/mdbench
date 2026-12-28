//! Reviewed text checks are separate from executable packs.
mod scoring;
use super::{
    History, Screen,
    frame::{Confirm, Frame, Overlay, scroll},
};
use mdbench::{
    author::discovery::{self, Choice, Discovery, Plan},
    cli,
    input::Snapshot,
};
use opentui::input::KeyCode;
use scoring::Scoring;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

pub(super) enum Panel {
    Consent(Confirm, Box<Snapshot>, Plan),
    Busy(Arc<AtomicBool>, Arc<AtomicUsize>, usize, Choice),
    List(Box<Discovery>, usize, Box<Scoring>),
}
impl Panel {
    pub fn list(data: Discovery) -> Self {
        Self::List(
            Box::new(data),
            0,
            Box::new(Scoring::new(Default::default())),
        )
    }
    pub fn load(db: &mdbench::store::Store, d: Discovery) -> mdbench::report::Result<Self> {
        let book = db.workbook(&d)?;
        Ok(Self::List(Box::new(d), 0, Box::new(Scoring::new(book))))
    }
    pub fn editor(&mut self) -> Option<&mut super::editor::Editor> {
        if let Self::List(_, _, state) = self {
            state.editor()
        } else {
            None
        }
    }
    pub fn running(&self) -> bool {
        matches!(self, Self::Busy(..)) || matches!(self,Self::List(_,_,s) if s.running())
    }
    pub fn choose_runner(&mut self, choice: Choice) {
        if let Self::List(_, _, state) = self {
            state.once = Some(choice);
        }
    }
    pub fn draw(&mut self, f: &mut Frame, saved: Option<Choice>) {
        match self {
            Self::Consent(confirm, ..) => confirm.draw(f),
            Self::Busy(stop, step, total, choice) => {
                let n = step.load(Ordering::Acquire);
                f.line(&format!("Creating tests · {}", choice.label()));
                f.line("");
                if stop.load(Ordering::Acquire) {
                    f.line("Stopping…")
                } else if n == usize::MAX {
                    f.line(if choice.external() {
                        "Checking accounts…"
                    } else {
                        "Preparing…"
                    })
                } else if n < 3 {
                    f.line(&format!("Reviewing the skill   {}/3", n + 1))
                } else if n < discovery::REVIEW_LIMIT {
                    f.line("Checking coverage gaps…")
                } else {
                    let step = n - discovery::REVIEW_LIMIT;
                    let label = if step.is_multiple_of(2) {
                        "Drafting"
                    } else {
                        "Checking"
                    };
                    f.line(&format!("{label} test   {}/{}", step / 2 + 1, total))
                }
                f.footer("Esc Stop and keep saved work")
            }
            Self::List(data, row, state) => {
                if state.draw(f) {
                    return;
                }
                let selected = data.selected();
                let ready = &state.book.ready;
                let label = format!("{} ready", ready.len());
                f.pair(
                    "Skill tests",
                    if ready.is_empty() {
                        "Unverified"
                    } else {
                        &label
                    },
                    false,
                );
                if ready.is_empty() {
                    f.line(&data.model);
                } else {
                    let runner = state.once.or(data.answer_model(saved));
                    f.pair(
                        &format!("M  {}", runner.map_or("Choose answer model", Choice::label)),
                        if state.once.is_some() {
                            "This run"
                        } else {
                            "Answers"
                        },
                        false,
                    );
                }
                f.line(&format!(
                    "{} reviews   {} of {} drafted",
                    data.reviews.len(),
                    data.completed(),
                    data.requested
                ));
                f.line("");
                if selected.is_empty() {
                    f.line("No ranked tests yet.");
                    f.footer("I Review notes   Esc Main");
                    return;
                }
                let visible = f.height - 8;
                let start = (*row + 1).saturating_sub(visible);
                for (index, r) in selected.iter().enumerate().skip(start).take(visible) {
                    let mark = if index == *row { ">" } else { " " };
                    let label = if ready.contains_key(&(index + 1)) {
                        "Ready".into()
                    } else if let Some(test) = &r.test {
                        let note = match &r.audit {
                            Some(a) if a.needs_revision => "Edit · ",
                            None => "Unchecked · ",
                            _ if test.control_issue().is_some() => "Edit · ",
                            _ => "",
                        };
                        format!("{note}P {}", r.priority)
                    } else if r.issue.is_some() {
                        "Incomplete".into()
                    } else {
                        "Pending".into()
                    };
                    f.pair(
                        &format!("{mark}  {:02}  {}", index + 1, r.idea.title),
                        &label,
                        index == *row,
                    )
                }
                f.line("");
                f.line(if ready.is_empty() {
                    "Priority order · no scores yet"
                } else if state.book.scores.is_empty() {
                    "R Run   A Supply answer"
                } else {
                    "R Run   A Answer   S Last score"
                });
                f.footer("Enter Test   I Why   E Edit   Esc Main");
            }
        }
    }
}

impl Screen {
    pub fn propose_discovery(&mut self, skill: Snapshot, count: usize, choice: Choice) {
        if let Err(e) = discovery::require_clients(choice) {
            self.error(e);
            return;
        }
        let plan = Plan::new(&skill, count, None, choice)
            .and_then(|plan| Ok((plan, plan.summary(&skill)?)));
        match plan {
            Ok((plan, summary)) => {
                let title = if choice.external() {
                    "Share skill and create tests?"
                } else {
                    "Create tests on this Mac?"
                };
                self.discovery = Some(Panel::Consent(
                    Confirm::new(
                        title,
                        summary,
                        if choice.external() {
                            "Included usage only"
                        } else {
                            "Create tests"
                        },
                    ),
                    Box::new(skill),
                    plan,
                ))
            }
            Err(e) => self.error(e),
        }
    }
    pub fn discovery_key(&mut self, key: KeyCode, height: usize) {
        use KeyCode::*;
        match self.score_key(key, height) {
            Ok(true) => return,
            Err(e) => {
                self.error(e);
                return;
            }
            _ => (),
        }
        let Some(view) = self.discovery.as_mut() else {
            return;
        };
        match view {
            Panel::Consent(confirm, ..) => {
                let Some(approved) = confirm.key(key, height) else {
                    return;
                };
                let Some(Panel::Consent(_, skill, plan)) = self.discovery.take() else {
                    unreachable!()
                };
                if !approved {
                    return;
                }
                let stop = Arc::new(AtomicBool::new(false));
                let step = Arc::new(AtomicUsize::new(usize::MAX));
                self.discovery = Some(Panel::Busy(
                    stop.clone(),
                    step.clone(),
                    plan.count,
                    plan.choice,
                ));
                self.defer(move || {
                    let result = cli::history().and_then(|db| {
                        db.discover(&skill, plan, &stop, |n| step.store(n, Ordering::Release))
                    });
                    let history = History::load();
                    Ok(Box::new(move |s| {
                        s.history = history;
                        if step.load(Ordering::Acquire) != usize::MAX {
                            s.setup.once = None;
                        }
                        s.discovery = None;
                        match result {
                            Ok(d) => {
                                s.discovery = Some(Panel::list(d));
                                s.choosing = false;
                            }
                            Err(e) => s.error(e),
                        }
                    }))
                });
                if self.job.is_none() {
                    self.discovery = None;
                }
            }
            Panel::Busy(stop, ..) => {
                if key == Escape {
                    stop.store(true, Ordering::Release)
                }
            }
            Panel::List(d, row, _) => {
                let rows = d.selected();
                match key {
                    Escape => {
                        self.discovery = None;
                        self.choosing = false;
                    }
                    Char('i') if rows.is_empty() => {
                        let mut notes = String::new();
                        for (role, ideas) in &d.reviews {
                            notes.push_str(&format!("{role}\n"));
                            for idea in ideas {
                                notes.push_str(&format!("  {}\n", idea.title));
                            }
                        }
                        self.overlay = Some(Overlay::new("Saved review notes", notes))
                    }
                    Enter | Char('i') if !rows.is_empty() => {
                        let r = &rows[*row];
                        let idea = &r.idea;
                        let body = if key == Enter
                            && let Some(t) = &r.test
                        {
                            let mut detail = format!(
                                "{}\n\n{}\n\nSkill rule · line {}\n{}\n\nExpected\n{}\n\nChecks\n• {}\n\nCounterexample\n{}",
                                t.task,
                                t.setup,
                                idea.line,
                                idea.quote,
                                t.expected,
                                t.checks.join("\n• "),
                                t.counterexample
                            );
                            if !t.alternative.is_empty() || !t.second_mistake.is_empty() {
                                detail.push_str(&format!(
                                    "\n\nOther valid answer\n{}\n\nOther mistake\n{}",
                                    t.alternative, t.second_mistake
                                ));
                            }
                            if let Some(issue) = t.control_issue() {
                                detail = format!("Checks need work\n{issue}\n\n{detail}");
                            }
                            detail
                        } else {
                            let roles = r.reviewers.iter().cloned().collect::<Vec<_>>().join(", ");
                            format!(
                                "From line {} · {roles}\n{}\n\n{}\n\n{}\n\nPriority {}\nImpact {} × 5 + frequency {} + 2 per additional reviewer.",
                                idea.line,
                                idea.quote,
                                idea.failure,
                                idea.risk,
                                r.priority,
                                idea.impact,
                                idea.frequency
                            )
                        };
                        let body = match &r.audit {
                            Some(a) => {
                                let title = if a.needs_revision {
                                    "Needs revision"
                                } else {
                                    "Independent review"
                                };
                                format!("{title}\n{}\n\n{body}", a.reason)
                            }
                            None => body,
                        };
                        let reason = r
                            .issue
                            .as_deref()
                            .or_else(|| r.test.as_ref()?.review_note());
                        let body = if let Some(reason) = reason {
                            format!("{reason}\n\n{body}")
                        } else {
                            body
                        };
                        self.overlay = Some(Overlay::new(
                            format!("{:02}  {}", *row + 1, idea.title),
                            body,
                        ));
                    }
                    _ => {
                        scroll(key, row, height - 7);
                        *row = (*row).min(rows.len().saturating_sub(1));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{attach, options};
    use opentui::testing::TestApp;

    #[test]
    fn consent_defaults_to_cancel_and_never_edits_the_picker() {
        let app = TestApp::with_options(80, 24, options());
        let mut state = Screen {
            choosing: true,
            ..Screen::default()
        };
        let skill = Snapshot::paste("Keep the original flags".as_bytes()).unwrap();
        state.propose_discovery(skill, 10, Choice::Apple);
        attach(&app, state, true);
        assert!(app.text().contains(">  Cancel"));
        assert!(app.text().contains("25 local requests"));
        app.press("enter");
        assert!(app.text().contains("New evaluation"));
    }

    #[test]
    fn only_fresh_skill_setups_offer_model_authoring() {
        use mdbench::draft::Conditions;
        let mut setup = crate::ui::Setup::default();
        setup.saved = Some(Choice::Recorded);
        assert!(!setup.creates_skill_tests());
        setup.once = Some(Choice::Neon);
        assert!(setup.creates_skill_tests());
        setup.config.conditions = Conditions::Compare;
        assert!(!setup.creates_skill_tests());
        setup.config.conditions = Conditions::Skill;
        setup.config.source = Some(cli::BUILTIN.into());
        assert!(!setup.creates_skill_tests());
    }
}
