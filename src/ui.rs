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
        mount(&app, path, env::var_os("NO_COLOR").is_some());
        app.run()
    });
    if result.is_err() {
        eprintln!("mdbench: Terminal unavailable. See mdbench --help for commands.");
        return ExitCode::from(4);
    }
    ExitCode::SUCCESS
}

fn mount(app: &App, path: Option<OsString>, mono: bool) {
    let title = if path.is_some() {
        " New evaluation"
    } else {
        " mdBench"
    };
    let heading = Text::new(app, title).bold();
    if !mono {
        heading.fg(app.theme().accent);
    }
    app.root().add(&heading);
    app.root().add(&Text::new(app, "\n Q Quit"));
    app.on_key(|cx, key| {
        if key.matches("q") || key.matches("escape") {
            cx.quit();
        }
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
