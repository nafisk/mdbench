use mdbench::Command;
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

const HELP: &str = "mdbench [SKILL.md | DIRECTORY]
mdbench --help

Open a skill or start a new evaluation in the terminal UI (tui feature).";

fn main() -> ExitCode {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let (message, code) = match mdbench::parse(&args) {
        Ok(Command::Help) => {
            return match writeln!(io::stdout().lock(), "{HELP}") {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::from(4),
            };
        }
        Ok(Command::Interactive(_)) => (
            "Interactive mode needs the mdbench terminal package. Build with cargo build --features tui.",
            2,
        ),
        Err(message) => (message, 2),
    };
    let _ = writeln!(io::stderr().lock(), "mdbench: {message}");
    ExitCode::from(code)
}
