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
        exit_on_ctrl_c: false,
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

mod controller;
mod discovery;
mod draft;
mod editor;
mod events;
mod frame;
mod history;
mod models;
mod paths;
mod plan;
mod reader;
mod recover;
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
    discovery: Option<discovery::Panel>,
    models: Option<models::Picker>,
    job: Option<events::Job>,
    feed: events::Feed,
    confirm: Option<(recover::Choice, frame::Confirm)>,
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
            if self.job.is_none() && self.active.is_none() {
                f.line("Q Quit");
            }
        } else if let Some(dialog) = &mut self.overlay {
            dialog.draw(&mut f);
        } else if let Some(picker) = &self.models {
            picker.draw(&mut f, self.setup.saved);
        } else if let Some(panel) = &mut self.discovery {
            panel.draw(&mut f);
        } else if let Some((_, dialog)) = &mut self.confirm {
            dialog.draw(&mut f);
        } else if let Some(active) = &self.active {
            if active.author.is_some()
                && let Some(review) = &mut self.review
            {
                review.draw(&mut f);
                f.footer(if active.stop.load(std::sync::atomic::Ordering::Acquire) {
                    "Stopping…"
                } else {
                    "Saving draft…    Ctrl+C Stop"
                });
            } else if let Some(r) = &mut self.reader {
                r.draw(&mut f);
            } else {
                f.line("Simulation");
                f.line("");
                f.line(if active.stop.load(std::sync::atomic::Ordering::Acquire) {
                    "Stopping…"
                } else {
                    "Running tests…"
                });
                f.footer("Ctrl+C Stop");
            }
        } else if self.job.is_some() {
            f.line("Loading…");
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
            let (pin, plan, id, number, supplied) = (
                view.run.skill,
                view.plan,
                view.run.id,
                view.number,
                view.run.skill.is_some(),
            );
            let previous = self
                .setup
                .snapshot
                .as_ref()
                .filter(|s| s.source().is_some() && Some(s.digest("instruction")) == pin)
                .and(self.setup.selected_path.clone());
            self.defer(move || {
                let name = match pin {
                    Some(pin) => mdbench::cli::history()?.reviewed_name(plan, pin)?,
                    None => None,
                };
                let parent = Parent {
                    id,
                    number,
                    name,
                    supplied,
                };
                let mut setup = Setup::new(Paths::default(), None, Some(parent));
                if let Some(path) = previous {
                    setup.path = editor::Editor::new(path);
                }
                Ok(Box::new(move |s| {
                    s.version = Some(setup);
                    s.choosing = true;
                }))
            });
            return;
        }
        self.choosing = true;
    }

    fn key(&mut self, app: &App, key: KeyCode) {
        let (cols, rows) = app.size();
        if cols < 40 || rows < 16 {
            if self.job.is_none()
                && self.active.is_none()
                && matches!(key, KeyCode::Char('q') | KeyCode::Escape)
            {
                app.quit();
            }
            return;
        }
        if let Some(dialog) = &mut self.overlay {
            if dialog.key(key, rows.into()) {
                self.overlay = None;
            }
            return;
        }
        if self.models.is_some() {
            self.model_key(key);
            return;
        }
        if self.discovery.is_some() {
            self.discovery_key(key, rows.into());
            return;
        }
        if self.job.is_some() {
            return;
        }
        if let Some((_, prompt)) = &mut self.confirm {
            if let Some(yes) = prompt.key(key, rows.into()) {
                let (choice, _) = self.confirm.take().unwrap();
                if yes {
                    choice.apply(self);
                }
            }
            return;
        }
        if self.active.as_ref().is_some_and(|a| a.author.is_some())
            && let Some(r) = &mut self.review
        {
            if !r.browse_active(key, rows.into()) {
                self.ask_stop()
            }
            return;
        }
        if self.active.is_some() && self.reader.is_none() {
            if key == KeyCode::Escape {
                self.ask_stop()
            }
            return;
        }
        if self.active.is_none()
            && let Some(mut review) = self.review.take()
        {
            if review.needs_store(key) {
                self.defer(move || {
                    let action = review.key(key, rows.into());
                    Ok(Box::new(move |s| {
                        s.review = Some(review);
                        s.review_action(action);
                    }))
                });
            } else {
                let action = review.key(key, rows.into());
                self.review = Some(review);
                self.review_action(action);
            }
            return;
        }
        if self.choosing && self.active.is_none() {
            let picker = self.chooser();
            if picker.navigation() && picker.parent.is_none() {
                if key == KeyCode::Char('s') {
                    let saved = picker.saved;
                    self.select_model(models::Purpose::Settings, saved);
                    return;
                }
                if picker.opens_model(key) {
                    let purpose = if picker.saved.is_none() {
                        models::Purpose::First
                    } else {
                        models::Purpose::Once
                    };
                    let current = picker.once.or(picker.saved);
                    self.select_model(purpose, current);
                    return;
                }
            }
            let pack = picker.changes_pack(key);
            if key == KeyCode::Char('q') && picker.navigation() {
                app.quit();
            } else if pack {
                let mut setup = std::mem::take(picker);
                self.defer(move || {
                    setup.key(key, rows.into());
                    Ok(Box::new(move |s| *s.chooser() = setup))
                });
            } else if picker.key(key, rows.into()) {
                self.setup.once = None;
                self.choosing = false;
            } else if std::mem::take(&mut picker.requested) {
                if picker.creates_skill_tests()
                    && let Some(skill) = picker.snapshot.clone()
                {
                    let count = picker.config.count;
                    if picker.saved.is_none() && picker.once.is_none() {
                        self.select_model(models::Purpose::Start, None);
                        return;
                    }
                    let choice = picker.choice();
                    self.propose_discovery(skill, count, None, choice);
                    return;
                }
                let mut setup = std::mem::take(picker);
                self.defer(move || {
                    let review = draft::Review::open(&setup);
                    if review.is_ok() {
                        setup.once = None;
                    }
                    Ok(Box::new(move |s| {
                        *s.chooser() = setup;
                        match review {
                            Ok(r) => s.review = Some(r),
                            Err(e) => s.error(e),
                        }
                    }))
                });
            }
            return;
        }
        if let Some(reader) = &mut self.reader {
            match reader.key(key, rows.into()) {
                Action::Stay => {}
                Action::Back if self.active.is_some() => self.ask_stop(),
                Action::Back => {
                    self.reader = None;
                    self.version = None;
                    self.feed = Default::default();
                }
                Action::Version => self.version(),
                Action::Pick(choice) => self.pick(choice),
                Action::Recover(run, key) => self.defer(move || {
                    let prompt = recover::Choice::prompt(run, key)?;
                    Ok(Box::new(move |s| s.confirm = Some(prompt)))
                }),
                Action::Load => {
                    if let Some(selection) = reader.selection() {
                        self.feed.request(selection);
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
                    "N  New evaluation\nS  Default model\nEnter  Open selection\nUp/Down  Move\nQ  Quit",
                ))
            }
            KeyCode::Char('s') => self.select_model(models::Purpose::Settings, self.setup.saved),
            KeyCode::Char('n') => self.choosing = true,
            KeyCode::Enter if self.history.selected == 0 => self.choosing = true,
            KeyCode::Enter if self.history.current_discovery().is_some() => {
                let id = self.history.current_discovery().unwrap();
                self.defer(move || {
                    let db = mdbench::cli::history()?;
                    let panel = discovery::Panel::load(&db, db.discovery(id)?)?;
                    Ok(Box::new(move |s| s.discovery = Some(panel)))
                })
            }
            KeyCode::Enter if self.history.current_draft().is_some() => {
                let id = self.history.current_draft().unwrap();
                self.defer(move || {
                    let view = draft::Review::authored(&mdbench::cli::history()?, id)?;
                    Ok(Box::new(move |s| s.review = Some(view)))
                });
            }
            KeyCode::Enter => {
                if let Some(id) = self.history.current().map(|row| row.id) {
                    self.defer(move || {
                        let card = Reader::load(&mdbench::cli::history()?, id, None, None)?;
                        Ok(Box::new(move |s| s.present(card)))
                    });
                } else {
                    self.overlay = Some(Overlay::new("History", "Saved result unavailable."));
                }
            }
            _ => self.history.navigate(key, rows.into()),
        }
    }
}

fn mount(app: &App, path: Option<OsString>, mono: bool) {
    let supplied = path.is_some();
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
    let mut state = Screen {
        setup,
        ..Screen::default()
    };
    state.defer(move || {
        let history = History::load();
        Ok(Box::new(move |s| {
            s.choosing = supplied || history.selected == 0;
            s.setup.saved = history.model;
            s.history = history;
        }))
    });
    attach(app, state, mono);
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
    app.set_interval(std::time::Duration::from_millis(40), move |cx| {
        if cx.is_quitting() {
            return;
        }
        let mut state = state.borrow_mut();
        if state.poll() {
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
            && state.job.is_none()
            && state.models.is_none()
            && state.confirm.is_none()
            && (state.discovery.is_some() || state.choosing || state.review.is_some())
            && state.overlay.is_none()
            && !cx.is_quitting()
        {
            if let Some(panel) = &mut state.discovery {
                if let Some(editor) = panel.editor() {
                    editor.insert(content);
                }
            } else if let Some(review) = &mut state.review {
                review.put(content);
            } else {
                state.chooser().put(content);
            }
            state.draw(cx, &text, mono);
        }
    });
    app.on_key(move |cx, key| {
        if key.kind == opentui::input::KeyEventKind::Press && key.matches("ctrl+c") {
            let mut state = screen.borrow_mut();
            if state.models.is_some() && state.job.is_some() {
                state.model_key(KeyCode::Escape);
                state.draw(cx, &widget, mono);
            } else if state
                .discovery
                .as_ref()
                .is_some_and(discovery::Panel::running)
            {
                state.discovery_key(KeyCode::Escape, cx.size().1.into());
                state.draw(cx, &widget, mono);
            } else if state.active.is_some() {
                state.interrupt();
                state.draw(cx, &widget, mono);
            } else {
                cx.quit();
            }
            return;
        }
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
        let editing = if let Some(panel) = &mut state.discovery {
            panel.editor().is_some()
        } else if let Some(review) = &mut state.review {
            review.editing()
        } else {
            state.choosing && state.chooser().editing()
        };
        let code = match key.code {
            KeyCode::Char(c) if !editing => KeyCode::Char(c.to_ascii_lowercase()),
            other => other,
        };
        state.key(cx, code);
        if state.job.is_none() || state.models.is_some() {
            state.draw(cx, &widget, mono);
        }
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
        assert!(app.text().contains("S Settings  Q Quit"));
        app.press("q");
        assert!(app.is_quitting());
    }

    #[test]
    fn idle_resize_screen_allows_exit() {
        for key in ["q", "escape"] {
            let app = TestApp::with_options(39, 15, options());
            attach(&app, Screen::default(), true);
            assert!(app.text().contains("Q Quit"));
            app.press(key);
            assert!(app.is_quitting());
        }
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
