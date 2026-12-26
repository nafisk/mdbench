//! The native host owns raw mode, signal delivery and terminal restoration.
use opentui::{native::MouseTracking, prelude::*};
use std::{
    env,
    ffi::OsString,
    io::{self, IsTerminal},
    process::ExitCode,
};

fn options() -> AppOptions {
    let mut options = AppOptions {
        copy_on_select: false,
        tab_focus: false,
        ..AppOptions::default().with_theme(Theme::terminal())
    };
    options.host.terminal.mouse = MouseTracking::Off;
    options
}

pub fn run(path: Option<OsString>) -> ExitCode {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        eprintln!("mdbench: Interactive mode needs a terminal. See mdbench --help for commands.");
        return ExitCode::from(2);
    }
    let Ok(signals) = mdbench::cli::Interrupts::listen() else {
        eprintln!("mdbench: Cannot register interrupt handler.");
        return ExitCode::from(4);
    };
    let pending = signals.flag.clone();
    let result = App::new(options()).and_then(|app| {
        app.defer(move |cx| {
            if pending.load(std::sync::atomic::Ordering::Acquire) {
                cx.quit();
            }
        });
        mount(
            &app,
            path,
            env::var_os("NO_COLOR").is_some_and(|s| !s.is_empty())
                || env::var("TERM").as_deref() == Ok("dumb"),
        );
        app.run()
    });
    if result.is_err() {
        eprintln!("mdbench: Terminal unavailable. See mdbench --help for commands.");
        return ExitCode::from(4);
    }
    ExitCode::SUCCESS
}

mod draft;
mod editor;
mod frame;
mod history;
mod paths;
mod plan;
mod reader;
mod setup;

use frame::{Frame, Overlay};
use history::History;
use paths::Paths;
use reader::{Action, Card, Reader};
use setup::{Parent, Setup};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Screen {
    history: History,
    review: Option<draft::Review>,
    active: Option<plan::Active>,
    setup: Setup,
    choosing: bool,
    version: Option<Setup>,
    reader: Option<Reader>,
    overlay: Option<Overlay>,
}

impl Screen {
    fn draw(&mut self, app: &App, widget: &Text, mono: bool) {
        let mut f = Frame::new(app);
        if !f.fits() {
            f.line("Resize to 40 x 16");
        } else if let Some(dialog) = &mut self.overlay {
            dialog.draw(&mut f);
        } else if let Some(active) = &self.active {
            f.line("Simulation");
            f.line("");
            f.line(if active.stop.load(std::sync::atomic::Ordering::Acquire) {
                "Stopping…"
            } else {
                "Running tests…"
            });
            f.footer("Ctrl+C Stop");
        } else if let Some(review) = &mut self.review {
            review.draw(&mut f);
        } else if self.choosing {
            self.chooser().draw(&mut f);
        } else if let Some(reader) = &mut self.reader {
            reader.draw(&mut f);
        } else {
            self.history.draw(&mut f);
        }
        f.show(widget, mono);
    }

    fn chooser(&mut self) -> &mut Setup {
        self.version.as_mut().unwrap_or(&mut self.setup)
    }

    fn version(&mut self) {
        let Some(Reader {
            card: Card::Run(view, _),
            ..
        }) = &self.reader
        else {
            return;
        };
        if !self
            .version
            .as_ref()
            .and_then(|c| c.parent.as_ref())
            .is_some_and(|p| p.id == view.run.id)
        {
            let name = match view.run.skill {
                Some(pin) => {
                    match mdbench::cli::history().and_then(|db| db.reviewed_name(view.plan, pin)) {
                        Ok(value) => value,
                        Err(_) => {
                            self.overlay =
                                Some(Overlay::new("New version", "Reviewed skill unavailable."));
                            return;
                        }
                    }
                }
                None => None,
            };
            let parent = Parent {
                id: view.run.id,
                number: view.number,
                name,
                supplied: view.run.skill.is_some(),
            };
            let previous = self
                .setup
                .snapshot
                .as_ref()
                .filter(|s| s.source().is_some() && Some(s.digest("instruction")) == view.run.skill)
                .and(self.setup.selected_path.clone());
            let mut setup = Setup::new(Paths::default(), None, Some(parent));
            if let Some(path) = previous {
                setup.path = editor::Editor::new(path);
            }
            self.version = Some(setup);
        }
        self.choosing = true;
    }

    fn completed(&mut self, result: mdbench::report::Result<mdbench::run::Receipt>) {
        self.active = None;
        self.history = History::load();
        let card = result.and_then(|receipt| {
            let run = receipt.runs.first().ok_or_else(|| {
                mdbench::report::Problem::failed("Check the saved request in history.")
            })?;
            Card::load(&mdbench::cli::history()?, *run, None)
        });
        match card {
            Ok(card) => {
                let mut reader = Reader::new(card);
                reader.row = self.review.take().map_or(0, |r| r.row);
                self.reader = Some(reader);
                self.choosing = false;
                self.version = None;
            }
            Err(e) => self.overlay = Some(Overlay::new("Check history", e.message)),
        }
    }

    fn key(&mut self, app: &App, key: KeyCode) {
        let (cols, rows) = app.size();
        if cols < 40 || rows < 16 {
            return;
        }
        if let Some(dialog) = &mut self.overlay {
            if dialog.key(key, rows.into()) {
                self.overlay = None;
            }
            return;
        }
        if self.active.is_some() {
            return;
        }
        if let Some(review) = &mut self.review {
            let result = review.key(key, rows.into()).and_then(|action| {
                match action {
                    draft::Action::Back => self.review = None,
                    draft::Action::Launch(approved) => {
                        self.active = Some(plan::Active::start(approved)?)
                    }
                    draft::Action::Stay => {}
                }
                Ok(())
            });
            if let Err(problem) = result {
                self.overlay = Some(Overlay::new("Review tests", problem.message));
            }
            return;
        }
        if self.choosing {
            let picker = self.chooser();
            if key == KeyCode::Char('q') && picker.navigation() {
                app.quit();
            } else if picker.key(key, rows.into()) {
                self.choosing = false;
            } else if std::mem::take(&mut picker.requested) {
                match draft::Review::open(picker) {
                    Ok(draft) => self.review = Some(draft),
                    Err(problem) => {
                        self.overlay = Some(Overlay::new("Review tests", problem.message))
                    }
                }
            }
            return;
        }
        if let Some(reader) = &mut self.reader {
            match reader.key(key, rows.into()) {
                Action::Stay => {}
                Action::Back => {
                    self.reader = None;
                    self.version = None;
                }
                Action::Version => self.version(),
                Action::Load(n, t) => {
                    if let Card::Run(v, _) = &reader.card {
                        let detail = mdbench::cli::history()
                            .and_then(|db| db.inspect_set(v.run.id, Some((n, t)), v.grade_set));
                        match detail {
                            Ok(view) => {
                                if let Card::Run(v, _) = &mut reader.card {
                                    **v = view;
                                }
                            }
                            Err(_) => {
                                self.overlay =
                                    Some(Overlay::new("Unavailable", "Could not read this trial."))
                            }
                        }
                    }
                }
            }
            return;
        }
        match key {
            KeyCode::Char('q') | KeyCode::Escape => app.quit(),
            KeyCode::Char('?') => {
                self.overlay = Some(Overlay::new(
                    "Main",
                    "N  New evaluation\nEnter  Open selection\nUp/Down  Move\nQ  Quit",
                ))
            }
            KeyCode::Char('n') => self.choosing = true,
            KeyCode::Enter if self.history.selected == 0 => self.choosing = true,
            KeyCode::Enter => {
                let card = self.history.current().and_then(|row| {
                    let db = mdbench::cli::history().ok()?;
                    Card::load(&db, row.id, None).ok()
                });
                match card {
                    Some(card) => self.reader = Some(Reader::new(card)),
                    None => {
                        self.overlay = Some(Overlay::new("History", "Saved result unavailable."))
                    }
                }
            }
            _ => self.history.navigate(key, rows.into()),
        }
    }
}

fn mount(app: &App, path: Option<OsString>, mono: bool) {
    let history = History::load();
    let choosing = path.is_some() || history.selected == 0;
    let mut setup = Setup::new(
        Paths::default(),
        path.as_ref().and_then(|s| s.to_str().map(String::from)),
        None,
    );
    if path.is_some_and(|p| p.to_str().is_none()) {
        setup.dialog = Some(Overlay::new(
            "Invalid path",
            "Enter a UTF-8 path or paste the skill.",
        ));
    }
    attach(
        app,
        Screen {
            history,
            choosing,
            setup,
            ..Screen::default()
        },
        mono,
    );
}

fn attach(app: &App, state: Screen, mono: bool) {
    let screen = Rc::new(RefCell::new(state));
    let widget = Text::new(app, "").wrap(WrapMode::None).selectable(false);
    app.root().add(&widget);
    screen.borrow_mut().draw(app, &widget, mono);
    let state = screen.clone();
    let text = widget.clone();
    app.on_resize(move |cx, _, _| state.borrow_mut().draw(cx, &text, mono));
    let state = screen.clone();
    let text = widget.clone();
    app.set_interval(std::time::Duration::from_millis(80), move |cx| {
        if cx.is_quitting() {
            return;
        }
        let mut state = state.borrow_mut();
        if let Some(result) = state.active.as_mut().and_then(plan::Active::finished) {
            state.completed(result);
            state.draw(cx, &text, mono);
        }
    });
    let state = screen.clone();
    let text = widget.clone();
    app.on_paste(move |cx, content| {
        let mut state = state.borrow_mut();
        if cx.size().0 >= 40
            && cx.size().1 >= 16
            && state.active.is_none()
            && (state.choosing || state.review.is_some())
            && state.overlay.is_none()
            && !cx.is_quitting()
        {
            if let Some(review) = &mut state.review {
                review.put(content);
            } else {
                state.chooser().put(content);
            }
            state.draw(cx, &text, mono);
        }
    });
    app.on_key(move |cx, key| {
        if key.kind == opentui::input::KeyEventKind::Release
            || cx.is_quitting()
            || key.modifiers.contains(Modifiers::CTRL)
            || key.modifiers.contains(Modifiers::ALT)
            || key.modifiers.contains(Modifiers::SUPER)
            || key.modifiers.contains(Modifiers::META)
            || key.modifiers.contains(Modifiers::HYPER)
            || (key.kind == opentui::input::KeyEventKind::Repeat
                && matches!(key.code, KeyCode::Enter | KeyCode::Escape | KeyCode::F(_)))
        {
            return;
        }
        let mut state = screen.borrow_mut();
        let editing = if let Some(review) = &mut state.review {
            review.editing()
        } else {
            state.choosing && state.chooser().editing()
        };
        let code = match key.code {
            KeyCode::Char(c) if !editing => KeyCode::Char(c.to_ascii_lowercase()),
            other => other,
        };
        state.key(cx, code);
        state.draw(cx, &widget, mono);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentui::testing::TestApp;

    #[test]
    fn monochrome_entry() {
        let app = TestApp::with_options(40, 16, options());
        attach(
            &app,
            Screen {
                choosing: true,
                ..Screen::default()
            },
            true,
        );
        let frame = app.render();
        assert!(frame.row(0).contains("New evaluation"));
        assert_eq!(frame.cell(1, 0).unwrap().fg, Color::DEFAULT_FOREGROUND);
        assert!(frame.row(15).contains("B Paste"));
        app.press("escape");
        assert!(app.text().contains("mdBench"));
        app.press("q");
        assert!(app.is_quitting());
    }

    #[test]
    #[ignore = "requires the pseudoterminal provided by tests/terminal.py"]
    fn panic_in_terminal() {
        let app = App::new(options()).unwrap();
        mount(&app, None, true);
        app.on_key(|_, key| {
            if key.matches("x") {
                panic!("test terminal unwind")
            }
        });
        app.run().unwrap();
    }
}
