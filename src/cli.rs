//! Headless operations keep terminal initialization and execution out of local review.
use crate::{
    draft::{self, Conditions, Draft, Setup},
    identity::{ActivityId, Digest},
    input::{self, Root, Skill, Snapshot},
    pack::Pack,
    plan::{Preview, review},
    policy::Settings,
    report::{Problem, Report, Result, inert},
    store::{self, Store},
};
use serde_json::json;
use std::{
    env,
    ffi::OsString,
    fmt::Write,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};

const BUILTIN: &str = "mdbench/cli-maintenance";
pub const HELP: &str = "mdbench [SKILL.md | DIRECTORY]
mdbench plan --skill FILE_OR_DIRECTORY [--pack NAME] [--tests N] [--json]
mdbench plan --without-skill --pack NAME [--tests N] [--json]
mdbench review PLAN_ID [--json]

Use --skill - for piped text, --compare-without-skill for a baseline,
--trials N for repetitions, and --settings FILE for stage limits.
Planning and review are local. Interactive mode needs the tui feature.";

fn usage() -> Problem {
    Problem::invalid(
        "arguments",
        "Check the command and options with mdbench --help.",
    )
}
impl From<input::Error> for Problem {
    fn from(e: input::Error) -> Self {
        Self::invalid("input", e.to_string())
    }
}
impl From<store::Error> for Problem {
    fn from(e: store::Error) -> Self {
        match e {
            store::Error::Missing => {
                Self::invalid("missing", "Check the ID and the selected local history.")
            }
            store::Error::UnsafeData | store::Error::TooLarge => Self::invalid(
                "unsafe_input",
                "Remove credentials and unsupported data or reduce the input size.",
            ),
            store::Error::UnsafeLocation => Self::invalid(
                "location",
                "Choose a private, owner-controlled history folder.",
            ),
            _ => Self::failed("Cannot access local history. Check storage and permissions."),
        }
    }
}
impl From<review::Error> for Problem {
    fn from(e: review::Error) -> Self {
        match e {
            review::Error::Store(e) => e.into(),
            review::Error::Stale => Self::invalid("stale", "The draft changed. Review a new plan."),
            review::Error::Denied(_) => Self::invalid(
                "settings",
                "Check the requested stages, recipients and resource limits.",
            ),
            review::Error::Blocked(_) => {
                Self::invalid("blocked", "Choose a compatible, validated test pack.")
            }
        }
    }
}

fn history() -> Result<Store> {
    let path = env::var_os("MDBENCH_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".mdbench")))
        .ok_or_else(|| {
            Problem::invalid(
                "location",
                "Set MDBENCH_HOME to a private absolute directory.",
            )
        })?;
    if !path.is_absolute() {
        return Err(store::Error::UnsafeLocation.into());
    }
    input::check_path(
        path.to_str()
            .ok_or(input::Error::Path)?
            .trim_start_matches('/'),
    )?;
    Ok(Store::open(&path)?)
}

fn literal(path: &str) -> Result<(Root, String)> {
    let parent = match env::var_os("MDBENCH_INPUT_ROOT") {
        Some(path) => PathBuf::from(path),
        None => env::current_dir().map_err(|_| input::Error::Path)?,
    };
    let root = Root::open(&parent)?;
    if path == "." || path == "./" || Path::new(path) == parent {
        return Ok((root, ".".into()));
    }
    let name = if path.starts_with('/') {
        path.strip_prefix(parent.to_str().ok_or(input::Error::Path)?)
            .and_then(|p| p.strip_prefix('/'))
            .ok_or(input::Error::Path)?
    } else {
        path.strip_prefix("./").unwrap_or(path)
    };
    let name = name.trim_end_matches('/');
    input::check_path(name)?;
    Ok((root, name.into()))
}

fn read_file(path: &str) -> Result<String> {
    let (root, name) = literal(path)?;
    Ok(root.read(&name, input::FILE_LIMIT)?)
}
fn capture(path: &str) -> Result<Skill> {
    let snapshot = if path == "-" {
        if io::stdin().is_terminal() {
            return Err(Problem::invalid(
                "stdin",
                "Pipe Markdown to --skill - or select a file.",
            ));
        }
        Snapshot::paste(io::stdin().lock())?
    } else {
        let (root, name) = literal(path)?;
        root.skill(&name, &[])?
    };
    Ok(Skill::Reviewed(snapshot))
}

fn builtin() -> Result<Pack> {
    let root = Root::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/cli-maintenance"))?;
    let pack = Pack::load(
        &root,
        Some(
            "f5ab9575616fd68b3f5470e02e7be292057da502f97f6c94ee355c989488ec54"
                .parse()
                .expect("bundled revision"),
        ),
    )
    .map_err(|_| Problem::failed("Restore the bundled CLI maintenance pack."))?;
    if pack.manifest().source != BUILTIN {
        return Err(Problem::failed("Check the bundled pack identity."));
    }
    Ok(pack)
}

fn select_error(err: draft::Error) -> Problem {
    match err {
        draft::Error::Available(n) => Problem::invalid(
            "available",
            format!("Only {n} tests available. Reduce --tests or choose another pack."),
        ),
        draft::Error::InvalidCount => Problem::invalid("count", "Use a positive whole number."),
        _ => Problem::invalid(
            "selection",
            "Choose an available pack, split and test count.",
        ),
    }
}

fn plan(args: &[&str]) -> Result<Report> {
    let mut setup = Setup::default();
    let mut skill = None;
    let mut settings = None;
    let mut seen = std::collections::BTreeSet::new();
    let mut args = args.iter().copied();
    while let Some(flag) = args.next() {
        if !seen.insert(flag) {
            return Err(usage());
        }
        let mut value = || {
            args.next()
                .filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
                .ok_or_else(usage)
        };
        match flag {
            "--skill" => skill = Some(value()?),
            "--settings" => settings = Some(value()?),
            "--pack" => {
                setup.source = Some(
                    match value()? {
                        "cli-maintenance" => BUILTIN,
                        name => name,
                    }
                    .to_owned(),
                )
            }
            "--tests" => setup.count = draft::count(value()?).map_err(select_error)?,
            "--trials" => {
                setup.trials = draft::count(value()?)
                    .map_err(select_error)?
                    .try_into()
                    .map_err(|_| usage())?
            }
            "--split" => setup.split = Some(value()?.into()),
            "--without-skill" if setup.conditions == Conditions::Skill => {
                setup.conditions = Conditions::WithoutSkill
            }
            "--compare-without-skill" if setup.conditions == Conditions::Skill => {
                setup.conditions = Conditions::Compare
            }
            _ => return Err(usage()),
        }
    }
    let skill = match (skill, setup.conditions) {
        (None, Conditions::WithoutSkill) if setup.source.is_some() => Skill::NoSkill,
        (Some(_), Conditions::WithoutSkill) => return Err(usage()),
        (Some(path), _) => capture(path)?,
        _ => {
            return Err(Problem::invalid(
                "skill",
                "Choose --skill or use --without-skill with --pack.",
            ));
        }
    };
    let settings: Settings = match settings {
        Some(path) => serde_json::from_str(&read_file(path)?).map_err(|_| {
            Problem::invalid("settings", "Supply a valid stage settings JSON file.")
        })?,
        None => Settings::default(),
    };
    store::encode(&settings)?;
    let mut db = history()?;
    let pack = builtin()?;
    db.install_pack(&pack)?;
    let eligible = db.auto_eligible(pack.revision())?;
    let draft = Draft::select(&[&pack], setup, |_, case| eligible.contains(&case.id))
        .map_err(select_error)?;
    let id = ActivityId::new().map_err(|_| Problem::failed("Could not allocate a draft ID."))?;
    let plan = db.save_plan(id, &draft, &pack, &skill, &Preview::default(), settings)?;
    show_plan(&db, plan, false)
}

fn show_plan(db: &Store, id: Digest, detail: bool) -> Result<Report> {
    let review = db.review(id)?;
    let files = db.reviewed_files(id)?;
    let candidate = &review.candidate;
    let pack = db.pinned_pack(candidate.source().revision, None)?;
    let estimate = &review.estimate;
    let mut text = format!(
        "Local preview · {} tests × {} conditions × {} trials = {} trials\nPlan {id}\nDraft {} · revision {}\n{} · {} execution attempts · {} judge attempts · budget {}",
        candidate.members().len(),
        candidate.conditions().len(),
        candidate.repetitions(),
        candidate.slots(),
        review.draft,
        candidate.draft_revision(),
        inert(&candidate.source().name),
        estimate.execution_attempts,
        estimate.judge_attempts,
        estimate.budget
    );
    let mut cases = vec![];
    let inputs: Vec<_> = files
        .iter()
        .map(|(name, content)| {
            json!({
                "name":name,"bytes":content.len(),"digest":review.files[name]
            })
        })
        .collect();
    for (i, m) in candidate.members().iter().enumerate() {
        let case = pack
            .manifest()
            .cases
            .iter()
            .find(|c| c.id == m.id)
            .ok_or(store::Error::Corrupt)?;
        write!(text, "\n{:02}  {}", i + 1, inert(&case.title)).unwrap();
        let assignment = pack
            .review_asset(&case.assignment)
            .ok_or(store::Error::Corrupt)?;
        let public = pack.public_files(&case.id).ok_or(store::Error::Corrupt)?;
        let paths: Vec<_> = public.keys().copied().collect();
        if detail {
            write!(
                text,
                "\n    Task  {}\n    Deliver  {:?}\n    Inputs  {}",
                inert(assignment),
                case.deliverable,
                serde_json::to_string(&paths).unwrap()
            )
            .unwrap();
            for c in &case.checks {
                let kind = if c.improvement {
                    "Improvement"
                } else {
                    "Check"
                };
                write!(text, "\n    {kind}  {}", inert(&c.description)).unwrap();
            }
        }
        cases.push(json!({
            "id":case.id,"title":case.title,"checks":case.checks,"assignment":assignment,
            "deliverable":case.deliverable,"behavior":case.behavior,"inputs":paths,
        }));
    }
    if detail {
        for (name, digest) in &review.files {
            write!(text, "\nInput {}  {digest}", inert(name)).unwrap();
        }
        write!(
            text,
            "\nSuite {}\nConditions {}\nSettings {}",
            candidate.suite(),
            serde_json::to_string(candidate.conditions()).unwrap(),
            serde_json::to_string(&review.settings).unwrap()
        )
        .unwrap();
    }
    let ids = json!({"plan":id,"draft":review.draft,"suite":candidate.suite()});
    let data = json!({"review":review,"cases":cases,"inputs":inputs,
        "masked":["skill_contents","private_assets"],"dispatched":false});
    Ok(Report::complete(ids, data, text))
}

pub fn run(args: &[OsString]) -> Result<Report> {
    let mut args = args
        .iter()
        .map(|s| s.to_str().ok_or_else(usage))
        .collect::<Result<Vec<_>>>()?;
    if let Some(index) = args.iter().position(|s| *s == "--json") {
        args.remove(index);
        if args.contains(&"--json") || args.is_empty() {
            return Err(usage());
        }
    }
    match args.as_slice() {
        ["plan", rest @ ..] => plan(rest),
        ["review", id] => show_plan(&history()?, id.parse().map_err(|_| usage())?, true),
        _ => match crate::parse(&args.iter().map(OsString::from).collect::<Vec<_>>()) {
            Ok(crate::Command::Help) => Ok(Report::complete(
                json!({}),
                json!({"help":HELP}),
                HELP.into(),
            )),
            Ok(crate::Command::Interactive(_)) => Err(Problem::invalid(
                "terminal",
                "Interactive mode needs the mdbench terminal package. Build with cargo build --features tui.",
            )),
            Err(message) => Err(Problem::invalid("arguments", message)),
        },
    }
}
