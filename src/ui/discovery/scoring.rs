use super::*;
use crate::ui::editor::Editor;
use mdbench::{
    author::discovery::scoring::{Candidate, Evaluation, Sheet, Workbook},
    identity::Digest,
    report::Result,
};

const LABELS: [&str; 9] = [
    "Setup",
    "Task",
    "Check 1",
    "Check 2",
    "Check 3",
    "Correct answer",
    "Another correct answer",
    "Mistake",
    "Different mistake",
];
struct Form {
    fields: [Editor; 9],
    field: usize,
    confirm: Option<(Confirm, Digest)>,
}
impl Form {
    fn new(s: Sheet) -> Self {
        let [a, b, c] = s.checks;
        let [good, other] = s.accepted;
        let [bad, worse] = s.rejected;
        Self {
            fields: [s.setup, s.task, a, b, c, good, other, bad, worse].map(Editor::new),
            field: 0,
            confirm: None,
        }
    }
    fn sheet(&self) -> Sheet {
        let [setup, task, a, b, c, good, other, bad, worse] =
            self.fields.each_ref().map(|e| e.text.clone());
        Sheet {
            setup,
            task,
            checks: [a, b, c],
            accepted: [good, other],
            rejected: [bad, worse],
        }
    }
}
enum Mode {
    List,
    Edit(Box<Form>),
    Paste { skill: bool, editor: Editor },
    Review(Confirm, Box<Evaluation>),
    Running(Arc<AtomicBool>, Arc<AtomicUsize>),
}
pub(in crate::ui) struct Scoring {
    pub book: Workbook,
    pub once: Option<Choice>,
    mode: Mode,
}
impl Scoring {
    pub fn new(book: Workbook) -> Self {
        Self {
            book,
            once: None,
            mode: Mode::List,
        }
    }
    pub fn editor(&mut self) -> Option<&mut Editor> {
        match &mut self.mode {
            Mode::Edit(form) if form.confirm.is_none() => Some(&mut form.fields[form.field]),
            Mode::Paste { editor, .. } => Some(editor),
            _ => None,
        }
    }
    pub fn running(&self) -> bool {
        matches!(self.mode, Mode::Running(..))
    }
    pub fn draw(&mut self, f: &mut Frame) -> bool {
        match &mut self.mode {
            Mode::List => return false,
            Mode::Edit(form) => {
                if let Some((prompt, _)) = &mut form.confirm {
                    prompt.draw(f);
                    return true;
                }
                let i = form.field;
                let e = &form.fields[i];
                f.pair(LABELS[i], &format!("{}/9", i + 1), true);
                f.line(if (2..5).contains(&i) {
                    "+required text   -forbidden text"
                } else if i >= 5 {
                    "Enter the actual output"
                } else {
                    "Public input for this test"
                });
                f.line(if e.selected {
                    "Typing replaces this field"
                } else {
                    ""
                });
                f.editor(&e.text, e.cursor, f.height - 5);
                f.footer("Tab Next   F5 Validate   Esc Back");
            }
            Mode::Paste { skill, editor } => {
                f.line(if *skill {
                    "Paste original skill"
                } else {
                    "Paste an answer for this test"
                });
                f.editor(&editor.text, editor.cursor, f.height - 3);
                f.footer("Tab Review   Esc Back");
            }
            Mode::Review(prompt, _) => prompt.draw(f),
            Mode::Running(stop, n) => {
                let case = n.load(Ordering::Acquire);
                if case == 0 {
                    f.line("Preparing run…");
                } else {
                    f.line(&format!("Scoring test {case:02}"));
                }
                f.footer(if stop.load(Ordering::Acquire) {
                    "Stopping…"
                } else {
                    "Esc Stop"
                });
            }
        }
        true
    }
    fn review(&mut self, d: &Discovery, n: Option<usize>, candidate: Candidate) -> Result<()> {
        let plan = Evaluation::prepare(d, &self.book, n, candidate)?;
        let confirm = if plan.model().is_some_and(Choice::external) {
            Confirm::new(
                "Share skill and run tests?",
                plan.summary.clone(),
                "Included usage only",
            )
        } else {
            Confirm::new("Score reviewed tests?", plan.summary.clone(), "Run")
        };
        self.mode = Mode::Review(confirm, Box::new(plan));
        Ok(())
    }
}

impl Screen {
    pub(in crate::ui) fn score_key(&mut self, key: KeyCode, height: usize) -> Result<bool> {
        use KeyCode::*;
        let Some(Panel::List(d, row, state)) = &mut self.discovery else {
            return Ok(false);
        };
        let n = *row + 1;
        let id = d.id;
        let selected = state.once.or(d.answer_model(self.setup.saved));
        if self.job.is_some() && !state.running() {
            return Ok(true);
        }
        match &mut state.mode {
            Mode::List => match key {
                Char('e') => {
                    let Some(test) = d.selected().get(*row).and_then(|r| r.test.as_ref()) else {
                        return Ok(true);
                    };
                    let sheet = state
                        .book
                        .ready
                        .get(&n)
                        .map_or_else(|| Sheet::from_test(test), |c| c.sheet.clone());
                    state.mode = Mode::Edit(Box::new(Form::new(sheet)));
                }
                Char('a') if state.book.ready.contains_key(&n) => {
                    state.mode = Mode::Paste {
                        skill: false,
                        editor: Editor::default(),
                    }
                }
                Char('m') | Char('r') if !state.book.ready.is_empty() => {
                    let Some(choice) = selected.filter(|_| key == Char('r')) else {
                        self.select_model(crate::ui::models::Purpose::Run, selected);
                        return Ok(true);
                    };
                    if let Some(skill) = self
                        .setup
                        .snapshot
                        .clone()
                        .filter(|s| s.digest("instruction") == d.skill)
                    {
                        state.review(d, None, Candidate::Model(choice, skill))?
                    } else {
                        state.mode = Mode::Paste {
                            skill: true,
                            editor: Editor::default(),
                        };
                    }
                }
                Char('s') if !state.book.scores.is_empty() => {
                    let score = state.book.scores[0];
                    self.defer(move || {
                        let result = cli::history()?.skill_score(score)?;
                        Ok(Box::new(move |s| {
                            s.overlay =
                                Some(Overlay::new(format!("Score {score}"), result.summary()))
                        }))
                    })
                }
                Enter if state.book.ready.contains_key(&n) => {
                    self.overlay = Some(Overlay::new(
                        format!("Reviewed test {n:02}"),
                        state.book.ready[&n].sheet.summary(),
                    ));
                }
                _ => return Ok(false),
            },
            Mode::Edit(form) => {
                if let Some((prompt, digest)) = &mut form.confirm {
                    match prompt.key(key, height) {
                        None => (),
                        Some(false) => form.confirm = None,
                        Some(true) => {
                            let approval = *digest;
                            let sheet = form.sheet();
                            let once = state.once;
                            form.confirm = None;
                            self.defer(move || {
                                let db = cli::history()?;
                                let draft = db.discovery(id)?;
                                db.check_sheet(&draft, n, &sheet, Some(approval))?;
                                let book = db.workbook(&draft)?;
                                Ok(Box::new(move |s| {
                                    s.discovery = Some(Panel::List(
                                        Box::new(draft),
                                        n - 1,
                                        Box::new(Scoring {
                                            once,
                                            ..Scoring::new(book)
                                        }),
                                    ))
                                }))
                            })
                        }
                    }
                } else {
                    match key {
                        Escape => state.mode = Mode::List,
                        Tab if form.field < 8 => form.field += 1,
                        BackTab => form.field = form.field.saturating_sub(1),
                        Tab | F(5) => {
                            let sheet = form.sheet();
                            let digest = state.book.preview(d, n, &sheet)?;
                            let review = d.selected()[*row]
                                .audit
                                .as_ref()
                                .map_or("Independent review unavailable.", |a| a.reason.as_str());
                            let summary = format!(
                                "Original review\n{review}\n\n{}\n\nConfirm the examples and corrections. No test will run.",
                                sheet.summary()
                            );
                            form.confirm = Some((
                                Confirm::new("Save validated checks?", summary, "Save"),
                                digest,
                            ))
                        }
                        _ => {
                            form.fields[form.field].key(key);
                        }
                    }
                }
            }
            Mode::Paste { editor, skill } => match key {
                Escape => state.mode = Mode::List,
                Tab => {
                    if *skill {
                        let snap = Snapshot::paste(editor.text.as_bytes())?;
                        if let Some(choice) = selected {
                            state.review(d, None, Candidate::Model(choice, snap))?
                        }
                    } else {
                        let answers = [(n, editor.text.clone())].into();
                        state.review(d, Some(n), Candidate::Supplied(answers))?
                    }
                }
                _ => {
                    editor.key(key);
                }
            },
            Mode::Review(prompt, _) => {
                let Some(yes) = prompt.key(key, height) else {
                    return Ok(true);
                };
                let Mode::Review(_, plan) = std::mem::replace(&mut state.mode, Mode::List) else {
                    unreachable!()
                };
                if yes {
                    let stop = Arc::new(AtomicBool::new(false));
                    if plan.model().is_some() {
                        state.once = None;
                    }
                    let step = Arc::new(AtomicUsize::new(0));
                    state.mode = Mode::Running(stop.clone(), step.clone());
                    self.defer(move || {
                        let approval = plan.approval();
                        let result = cli::history().and_then(|db| {
                            db.evaluate(*plan, approval, &stop, |i| {
                                step.store(i, Ordering::Release)
                            })
                        });
                        Ok(Box::new(move |s| {
                            if let Some(Panel::List(_, _, state)) = &mut s.discovery {
                                state.mode = Mode::List;
                                match result {
                                    Ok(report) => {
                                        state.book.scores.insert(0, report.id);
                                        s.overlay = Some(Overlay::new(
                                            format!("Score {}", report.id),
                                            report.summary(),
                                        ))
                                    }
                                    Err(e) => s.error(e),
                                }
                            }
                        }))
                    })
                }
            }
            Mode::Running(stop, _) => {
                if key == Escape {
                    stop.store(true, Ordering::Release)
                }
            }
        }
        Ok(true)
    }
}
