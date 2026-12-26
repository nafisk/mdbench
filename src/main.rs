use mdbench::{cli, report::Report};
use std::{env, io, process::ExitCode};

#[cfg(feature = "tui")]
mod ui;

fn main() -> ExitCode {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let json = args.iter().any(|s| s == "--json");
    #[cfg(feature = "tui")]
    if !json && let Ok(mdbench::Command::Interactive(path)) = mdbench::parse(&args) {
        return ui::run(path);
    }
    let report = Report::from_result(cli::run(&args));
    ExitCode::from(
        report
            .emit(json, &mut io::stdout().lock(), &mut io::stderr().lock())
            .unwrap_or(4),
    )
}
