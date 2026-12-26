//! Shared mdBench core. Parsing never opens history or reads the selected file.
use std::{ffi::OsString, path::Path};

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Interactive(Option<OsString>),
}

pub fn parse(args: &[OsString]) -> Result<Command, &'static str> {
    match args {
        [] => Ok(Command::Interactive(None)),
        [arg] if arg == "-h" || arg == "--help" || arg == "help" => Ok(Command::Help),
        [arg] if !arg.is_empty() && !arg.as_encoded_bytes().starts_with(b"-") => {
            let path = Path::new(arg);
            let commands = [
                "list", "plan", "run", "show", "compare", "request", "close", "review", "grant",
                "draft", "discover", "settings", "pack", "export", "import", "pilot",
            ];
            if path.components().count() > 1
                || path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("md"))
                || (!arg.to_str().is_some_and(|arg| commands.contains(&arg)) && path.is_dir())
            {
                return Ok(Command::Interactive(Some(arg.clone())));
            }
            Err("Unknown command. Try mdbench --help.")
        }
        _ => Err("Invalid arguments. Try mdbench --help."),
    }
}

pub mod author;
pub mod calibration;
pub mod compare;
pub mod draft;
pub mod evidence;
pub mod identity;
pub mod import;
pub mod input;
pub mod metrics;
pub mod pack;
pub mod plan;
pub mod policy;
pub mod results;
pub mod score;
pub mod store;

pub mod cli;
pub mod report;

pub mod judge;
pub mod run;
pub mod runtime;
pub mod scheduler;
pub mod validate;
pub mod verify;

pub mod patch;
