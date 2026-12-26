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

mod frame;
mod reader;

use frame::{Frame, Overlay};
use reader::{Action, Card, Reader};
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
struct Screen {
    path: Option<OsString>,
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
        } else if let Some(reader) = &mut self.reader {
            reader.draw(&mut f);
        } else {
            f.line(if self.path.is_some() {
                "New evaluation"
            } else {
                "mdBench"
            });
            f.line("");
            f.line(">  Last result");
            f.footer("Enter Inspect    ? Help    Q Quit");
        }
        f.show(widget, mono);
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
        if let Some(reader) = &mut self.reader {
            match reader.key(key, rows.into()) {
                Action::Stay => {}
                Action::Back => self.reader = None,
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
                    "Help",
                    "Enter   Read the last saved result\nQ       Quit",
                ))
            }
            KeyCode::Enter => {
                let latest = mdbench::cli::history().and_then(|db| {
                    db.history()?
                        .into_iter()
                        .flatten()
                        .next()
                        .map(|s| Card::load(&db, s.id, None))
                        .transpose()
                });
                match latest {
                    Ok(Some(card)) => self.reader = Some(Reader::new(card)),
                    Ok(None) => self.overlay = Some(Overlay::new("History", "No saved results.")),
                    Err(_) => {
                        self.overlay = Some(Overlay::new("History", "Saved result unavailable."))
                    }
                }
            }
            _ => {}
        }
    }
}

fn mount(app: &App, path: Option<OsString>, mono: bool) {
    attach(
        app,
        Screen {
            path,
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
    app.on_key(move |cx, key| {
        if key.kind == opentui::input::KeyEventKind::Release
            || cx.is_quitting()
            || key.modifiers.contains(Modifiers::CTRL)
            || key.modifiers.contains(Modifiers::ALT)
            || key.modifiers.contains(Modifiers::SUPER)
            || key.modifiers.contains(Modifiers::META)
        {
            return;
        }
        let mut state = screen.borrow_mut();
        let code = match key.code {
            KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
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
        for (path, title) in [
            (None, "mdBench"),
            (Some("SKILL.md".into()), "New evaluation"),
        ] {
            let app = TestApp::with_options(40, 16, options());
            mount(&app, path, true);
            let screen = app.render();
            assert_eq!(screen.row(0).trim(), title);
            assert_eq!(screen.cell(1, 0).unwrap().fg, Color::DEFAULT_FOREGROUND);
            assert!(app.text().contains("Q Quit"));
            app.press("q");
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
