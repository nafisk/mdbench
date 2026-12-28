//! Headless operations keep terminal initialization and execution out of local review.
mod authoring;
mod discovery;
mod manage;
mod runs;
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
    sync::{Arc, atomic::AtomicBool},
};

pub const BUILTIN: &str = "mdbench/cli-maintenance";
pub const HELP: &str = "mdbench [SKILL.md | DIRECTORY]
mdbench plan --skill FILE_OR_DIRECTORY [--pack NAME] [--tests N] [--json]
mdbench plan --skill FILE [--also-skill FILE]... [--compare-without-skill]
mdbench plan --without-skill --pack NAME [--tests N] [--json]
mdbench plan --regrade RUN --settings FILE [--reverify]
mdbench settings [--check | --model astra|neon|both|apple|recorded]
mdbench discover --skill FILE [--tests N] [--after ID] [--model MODEL] [--approve ID]
mdbench discover --skill FILE [--tests N] [--after ID] --on-device
mdbench discover list | show ID
mdbench discover edit ID --case N [--file SHEET_JSON [--approve ID]]
mdbench discover run ID [--case N] (--skill FILE [--model MODEL] | --answers JSON_FILE) [--approve ID]
mdbench discover scores ID | result SCORE_ID
mdbench plan --skill FILE --generate [--tests N] (recorded simulation)
mdbench plan --extend DRAFT --tests TOTAL
mdbench plan --repair DRAFT --case N | --propose-checks DRAFT --case N
mdbench plan --continue-draft DRAFT | --reconcile-draft DRAFT
mdbench plan --validate DRAFT | --draft DRAFT [--compare-without-skill]
mdbench draft accept-checks|decline-checks ID --at-revision N --case INDEX
mdbench plan --continue RUN | --reconcile RUN
mdbench plan --from RUN --pilot --target score-8|success-1
mdbench pilot show RUN
mdbench plan --from RUN --rerun | --without-skill | --compare-without-skill
mdbench plan --from RUN --new-version FILE_OR_DIRECTORY [--accept-name-change]
mdbench plan --from RUN --skill FILE_OR_DIRECTORY [--tests N]
mdbench close RUN
mdbench review PLAN_ID [--json]
mdbench run PLAN_ID --approve PLAN_ID --grant GRANT_ID --request KEY
mdbench list
mdbench import FILE [--format mdbench|benchflow-selected-v1.1|benchflow-c40f5ef8]
mdbench import DIRECTORY --format harbor-v1
mdbench export RUN [--grade-set ID] [--format json|markdown]
mdbench show RUN [--grade-set ID] [--case N [--trial N]]
mdbench compare RUN [--against BASE] [--grade-set ID] [--against-grade-set ID]
mdbench request show KEY
mdbench request stop KEY
mdbench pack add|update DIRECTORY | list | remove SOURCE
mdbench pack retire|quarantine --file NOTICE_JSON
mdbench grant template PLAN_ID --json
mdbench grant apply --file POLICY_JSON
mdbench grant revoke GRANT_ID
mdbench draft list | show ID
mdbench draft edit ID --at-revision N --case INDEX --file EDIT_JSON

Use --skill - for piped text, --compare-without-skill for a baseline,
--trials N for repetitions, --workers N for concurrency and --settings FILE for stage limits.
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
            store::Error::ReadOnly => Self::invalid(
                "history_only",
                "This history is read-only. Inspect saved work and choose a verified writable history for new work.",
            ),
            store::Error::StorageFull => {
                Self::failed("History storage is full. Free space before resuming.")
            }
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
            review::Error::VerifierAssets => Self::invalid(
                "verifier_assets",
                "Restore the pinned starter, environment and verifier assets or omit --reverify.",
            ),
            review::Error::Stale => Self::invalid(
                "stale",
                "The draft or case status changed. Review a new plan.",
            ),
            review::Error::Denied(_) => Self::invalid(
                "settings",
                "Check the requested stages, recipients and resource limits.",
            ),
            review::Error::Blocked(crate::plan::Block::Environment) => Self::invalid(
                "environment",
                "This verifier needs a qualified local runtime and pinned image. Use the recorded simulation.",
            ),
            review::Error::Blocked(_) => {
                Self::invalid("blocked", "Choose a compatible, validated test pack.")
            }
        }
    }
}

fn history_path() -> Result<PathBuf> {
    if crate::policy::grant::untrusted_job() {
        return Err(Problem::invalid(
            "restricted_job",
            "Direct CI access to local history is disabled. Use a separate trusted operator context.",
        ));
    }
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
    Ok(path)
}

pub fn history() -> Result<Store> {
    Ok(Store::open(&history_path()?)?)
}

fn input_root() -> Result<PathBuf> {
    Ok(match env::var_os("MDBENCH_INPUT_ROOT") {
        Some(path) => PathBuf::from(path),
        None => env::current_dir().map_err(|_| input::Error::Path)?,
    })
}

fn literal(path: &str) -> Result<(Root, String)> {
    let parent = input_root()?;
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
fn capture(path: &str) -> Result<Snapshot> {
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
    Ok(snapshot)
}

pub(crate) fn builtin() -> Result<Pack> {
    let root = Root::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/cli-maintenance"))?;
    let pack = Pack::load(&root, Some(crate::runtime::bundled_revision()))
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
    use crate::run::Replay;
    if args.contains(&"--generate")
        || matches!(
            args.first().copied(),
            Some(
                "--extend"
                    | "--repair"
                    | "--propose-checks"
                    | "--continue-draft"
                    | "--reconcile-draft"
                    | "--validate"
                    | "--draft"
            )
        )
    {
        return authoring::plan(args);
    }
    if let ["--from", name, action, rest @ ..] = args
        && matches!(
            *action,
            "--pilot" | "--rerun" | "--without-skill" | "--new-version" | "--compare-without-skill"
        )
    {
        let mut db = history()?;
        let parent = db.resolve_run(name)?;
        let choice = match (*action, rest) {
            ("--pilot", ["--target", "score-8"]) => {
                Replay::Pilot(crate::calibration::Target::ScoreAtLeastEight)
            }
            ("--pilot", ["--target", "success-1"]) => {
                Replay::Pilot(crate::calibration::Target::BinarySuccess)
            }
            ("--rerun", []) => Replay::Rerun,
            ("--compare-without-skill", []) => Replay::CompareWithoutSkill,
            ("--without-skill", []) => Replay::WithoutSkill,
            ("--new-version", [path, flags @ ..])
                if matches!(flags, [] | ["--accept-name-change"]) =>
            {
                let snapshot = capture(path)?;
                Replay::NewVersion {
                    snapshot,
                    accept_name_change: !flags.is_empty(),
                }
            }
            _ => return Err(usage()),
        };
        let id = db.plan_replay(parent, choice)?;
        return show_plan(&db, id, false, None);
    }
    let mut setup = Setup::default();
    let mut parent = None;
    let mut skill = None;
    let mut additional = vec![];
    let mut settings = None;
    let mut local = None;
    let mut seen = std::collections::BTreeSet::new();
    let mut args = args.iter().copied();
    while let Some(flag) = args.next() {
        if flag != "--also-skill" && !seen.insert(flag) {
            return Err(usage());
        }
        let mut value = || {
            args.next()
                .filter(|arg| !arg.is_empty() && !arg.starts_with("--"))
                .ok_or_else(usage)
        };
        match flag {
            "--from" => parent = Some(value()?),
            "--skill" => skill = Some(value()?),
            "--also-skill" => additional.push(value()?),
            "--settings" => settings = Some(value()?),
            "--pack-root" => local = Some(manage::directory(value()?)?),
            "--behavior" => {
                setup.behaviors.insert(value()?.into());
            }
            "--pack" => {
                setup.source = Some(
                    match value()? {
                        "cli-maintenance" => BUILTIN,
                        "cli-judged" => crate::judge::SOURCE,
                        name => name,
                    }
                    .to_owned(),
                )
            }
            "--tests" => setup.count = draft::count(value()?).map_err(select_error)?,
            "--workers" => {
                setup.workers = Some(
                    draft::count(value()?)
                        .map_err(select_error)?
                        .try_into()
                        .map_err(|_| usage())?,
                )
            }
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
    if !additional.is_empty() && (skill.is_none() || additional.contains(&"-")) {
        return Err(usage());
    }
    let skill = match (skill, setup.conditions) {
        (None, Conditions::WithoutSkill) if setup.source.is_some() => Skill::NoSkill,
        (Some(_), Conditions::WithoutSkill) => return Err(usage()),
        (Some(path), _) => Skill::Reviewed(capture(path)?),
        _ => {
            return Err(Problem::invalid(
                "skill",
                "Choose --skill or use --without-skill with --pack.",
            ));
        }
    };
    let settings: Settings = match settings {
        Some(path) => read_settings(path)?,
        None if setup.source.as_deref() == Some(crate::judge::SOURCE) => crate::judge::defaults(),
        None => Settings::default(),
    };
    store::encode(&settings)?;
    let mut db = history()?;
    let (draft, pack) = select_tests(&mut db, setup, local.as_ref())?;
    let id = ActivityId::new().map_err(|_| Problem::failed("Could not allocate a draft ID."))?;
    let preview = Preview {
        capabilities: capabilities(&pack),
        parent: parent.map(|run| db.resolve_run(run)).transpose()?,
        ..Preview::default()
    };
    let mut skills = vec![skill];
    for path in additional {
        skills.push(Skill::Reviewed(capture(path)?))
    }
    let plan = db.save_conditions(id, &draft, &pack, &skills, &preview, settings)?;
    show_plan(&db, plan, false, local.as_ref())
}

use std::collections::{BTreeMap, BTreeSet};
type Catalog = (BTreeMap<Digest, Pack>, BTreeMap<Digest, BTreeSet<String>>);

pub fn capabilities(pack: &Pack) -> crate::plan::Capabilities {
    let mut caps = crate::plan::Capabilities::recorded();
    if pack.revision() == crate::judge::revision() {
        caps.checks.extend([
            crate::pack::CheckKind::Combined,
            crate::pack::CheckKind::Judged,
        ]);
    }
    caps
}

pub fn select_tests(db: &mut Store, setup: Setup, local: Option<&Root>) -> Result<(Draft, Pack)> {
    let (mut packs, eligible) = catalog(db, &setup, local)?;
    let draft = Draft::select(&packs.values().collect::<Vec<_>>(), setup, |p, c| {
        eligible[&p.revision()].contains(&c.id)
    })
    .map_err(select_error)?;
    let pack = packs
        .remove(&draft.source().revision)
        .ok_or(store::Error::Missing)?;
    Ok((draft, pack))
}

pub fn read_settings(path: &str) -> Result<Settings> {
    serde_json::from_str(&read_file(path)?)
        .map_err(|_| Problem::invalid("settings", "Supply a valid stage settings JSON file."))
}

fn catalog(db: &mut Store, setup: &Setup, local: Option<&Root>) -> Result<Catalog> {
    use crate::pack::{Validation, Verifier};
    let mut active = db.installed()?;
    if setup.source.as_deref() == Some(crate::judge::SOURCE)
        && !active.iter().any(|p| p.source == crate::judge::SOURCE)
    {
        let pack = builtin()?
            .judged_sample()
            .map_err(|_| Problem::failed("Check the recorded judge pack."))?;
        if pack.revision() != crate::judge::revision() {
            return Err(Problem::failed("Unexpected judge pack revision."));
        }
        db.install_pack(&pack)?;
        active = db.installed()?;
    }
    if setup.source.as_deref().is_none_or(|s| s == BUILTIN)
        && !active.iter().any(|p| p.source == BUILTIN)
    {
        let pack = builtin()?;
        db.install_pack(&pack)?;
        active = db.installed()?;
    }
    let mut packs = BTreeMap::new();
    let mut eligible = BTreeMap::new();
    for entry in active {
        if setup.source.is_none() && entry.source == crate::judge::SOURCE {
            continue;
        }
        if setup.source.as_ref().is_some_and(|s| *s != entry.source) {
            continue;
        }
        let pack = match db.pinned_pack(entry.revision, local) {
            Ok(pack) => pack,
            Err(_) if setup.source.is_none() => continue,
            Err(_) => {
                return Err(Problem::invalid(
                    "assets",
                    "Supply the matching files with --pack-root DIRECTORY.",
                ));
            }
        };
        let mut ids = db.auto_eligible(entry.revision)?;
        let caps = capabilities(&pack);
        for case in &pack.manifest().cases {
            if case.validation != Validation::ControlsV1
                || case.verifier != Verifier::RecordedV1
                || caps.supports(case).is_err()
            {
                ids.remove(&case.id);
            }
        }
        eligible.insert(entry.revision, ids);
        packs.insert(entry.revision, pack);
    }
    Ok((packs, eligible))
}

fn show_plan(db: &Store, id: Digest, detail: bool, local: Option<&Root>) -> Result<Report> {
    let _snapshot = db.db.unchecked_transaction().map_err(store::Error::from)?;
    let review = db.review(id)?;
    if let Some(spec) = &review.regrade {
        let mode = if spec.reverify {
            "Repeat recorded verification and judge"
        } else {
            "Judge saved findings"
        };
        let model = review
            .settings
            .judge
            .as_ref()
            .ok_or(store::Error::Corrupt)?;
        let text = format!(
            "{mode} · run {}\n{} · {} judge attempts · no execution\nGrade set {}\nPlan {id}",
            spec.run,
            inert(&model.model),
            review.estimate.judge_attempts,
            spec.id
        );
        return Ok(Report::complete(
            json!({"plan":id,"run":spec.run,"grade_set":spec.id}),
            json!({"review":review,"dispatched":false}),
            text,
        ));
    }
    let files = db.reviewed_files(id)?;
    let candidate = &review.candidate;
    let draft = db.draft(review.draft, Some(candidate.draft_revision()))?;
    if Digest::document(store::encode(&draft)?.as_bytes()) != review.draft_digest {
        return Err(store::Error::Corrupt.into());
    }
    let generated = review.candidate.source().revision == crate::author::pool_revision();
    let mut ids = json!({"plan":id,"draft":review.draft,"suite":candidate.suite()});
    let (draft_name, draft_revision) = if generated {
        let pin = review.authoring.ok_or(store::Error::Corrupt)?;
        let (author_id, rev): (String, i64) = db.db.query_row(
            "SELECT draft,revision FROM authored_selections WHERE id=?1",
            [pin.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ids["draft"] = json!(author_id);
        ids["review_snapshot"] = json!(review.draft);
        (author_id, rev.to_string())
    } else {
        (
            review.draft.to_string(),
            candidate.draft_revision().to_string(),
        )
    };
    let changed = db.draft(review.draft, None)?.revision() != draft.revision()
        || (generated && db.check_authored(&review, &draft).is_err());
    let notices = manage::lifecycle(db, &draft)?;
    let quarantined = notices.iter().any(|n| n["action"] == "quarantined");
    let stale = changed || quarantined;
    let pack = if local.is_none() && crate::runtime::supports(&review) {
        db.reviewed_pack(&review, None)
    } else {
        db.pinned_pack(candidate.source().revision, local)
    }
    .map_err(|_| {
        Problem::invalid(
            "assets",
            "Supply the reviewed pack with --pack-root DIRECTORY.",
        )
    })?;
    let estimate = &review.estimate;
    let mut text = format!(
        "Local preview · {} tests × {} conditions × {} trials = {} trials\nPlan {id}\nDraft {} · revision {}\n{} · {} execution attempts · {} judge attempts · budget {}",
        candidate.members().len(),
        candidate.conditions().len(),
        candidate.repetitions(),
        candidate.slots(),
        draft_name,
        draft_revision,
        inert(&candidate.source().name),
        estimate.execution_attempts,
        estimate.judge_attempts,
        estimate.budget
    );
    if let Some(pilot) = &review.pilot {
        let target = match pilot.target {
            crate::calibration::Target::ScoreAtLeastEight => "≥8/10",
            crate::calibration::Target::BinarySuccess => "success = 1",
        };
        write!(text,"\nCalibration pilot · {target} · fresh grant required\nRecorded samples cannot establish independence.").unwrap();
    }
    if candidate.conditions().len() > 1 {
        write!(
            text,
            "\nBalanced comparison · {} runs",
            candidate.conditions().len()
        )
        .unwrap();
        for (i, c) in candidate.conditions().iter().enumerate() {
            match c {
                crate::plan::Condition::Skill(pin) => write!(text, "\n  {}  Skill {pin}", i + 1),
                crate::plan::Condition::WithoutSkill => {
                    write!(text, "\n  {}  Without skill", i + 1)
                }
            }
            .unwrap();
        }
    }
    if let Some(parent) = review.parent {
        write!(text, "\nLinked to run {parent}").unwrap();
    }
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
        let row = draft
            .rows()
            .get(i)
            .filter(|r| r.id == m.id)
            .ok_or(store::Error::Corrupt)?;
        if let Some(custom) = &row.custom {
            write!(text, "\n{:02}  {}  (edited)", i + 1, inert(&row.title)).unwrap();
            if detail {
                write!(
                    text,
                    "\n    Task  {}\n    Setup  {}",
                    inert(&custom.assignment),
                    inert(&custom.setup)
                )
                .unwrap();
                for check in &custom.checks {
                    write!(text, "\n    Check  {}", inert(check)).unwrap();
                }
                for check in &custom.improvements {
                    write!(text, "\n    Improvement  {}", inert(check)).unwrap();
                }
            }
            cases.push(
                json!({"id":row.id,"title":row.title,"assignment":custom.assignment,
                "setup":custom.setup,"checks":custom.checks,"improvements":custom.improvements,
                "expected_present":custom.expected.is_some()}),
            );
            continue;
        }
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
    if quarantined {
        text.push_str("\nQuarantined case. Select an active replacement before launch.");
    }
    if changed {
        text.push_str("\nDraft changed. Create a new plan before approval.");
    }
    if !notices.is_empty() {
        write!(text, "\nNotices {}", json!(notices)).unwrap();
    }
    let data = json!({"review":review,"cases":cases,"inputs":inputs,
        "stale":stale,"workers":draft.setup().workers,"notices":notices,"masked":["skill_contents","private_assets"],"dispatched":false});
    let mut report = Report::complete(ids, data, text);
    if !crate::runtime::supports(&review) {
        let reason = "Preview only. Use the pinned zero-cost simulation. Live provider and isolation checks are incomplete.";
        report.data["launch_blocked"] = json!(reason);
        write!(report.text, "\n{reason}").unwrap();
    }
    if notices.iter().any(|event| event["action"] == "retired") {
        let warning =
            "A saved case is retired. Check the notice and replacement before approving replay.";
        report.warnings.push(warning.into());
    }
    Ok(report)
}

pub fn run(args: &[OsString]) -> Result<Report> {
    let mut args = args
        .iter()
        .map(|s| s.to_str().ok_or_else(usage))
        .collect::<Result<Vec<_>>>()?;
    let json_flag = args.iter().position(|s| *s == "--json");
    if let Some(index) = json_flag {
        if index != 0 && index + 1 != args.len() {
            return Err(usage());
        }
        args.remove(index);
        if args.contains(&"--json") || args.is_empty() {
            return Err(usage());
        }
    }
    match args.as_slice() {
        ["settings", rest @ ..] => discovery::settings(rest),
        ["discover", rest @ ..] => discovery::run(rest),
        ["plan", "--regrade", name, "--settings", file, flags @ ..]
            if matches!(flags, [] | ["--reverify"]) =>
        {
            let db = history()?;
            let settings = read_settings(file)?;
            let plan = db.plan_regrade(db.resolve_run(name)?, settings, !flags.is_empty())?;
            show_plan(&db, plan, false, None)
        }
        ["plan", "--continue", run] => runs::plan_recovery(run, false),
        ["plan", "--reconcile", run] => runs::plan_recovery(run, true),
        ["close", run] => runs::close(run),
        ["plan", rest @ ..] => plan(rest),
        ["review", id] => runs::review(id),
        ["review", id, "--pack-root", path] => show_plan(
            &history()?,
            id.parse().map_err(|_| usage())?,
            true,
            Some(&manage::directory(path)?),
        ),
        ["run", args @ ..] => runs::run(args),
        ["import", path, flags @ ..] => {
            let checked = match flags {
                [] | ["--format", "mdbench"] => crate::import::read(&read_file(path)?)?,
                ["--format", "harbor-v1"] => {
                    crate::import::harbor::read(&manage::directory(path)?)?
                }
                ["--format", "benchflow-selected-v1.1"] => {
                    crate::import::benchflow::selected(&read_file(path)?)?
                }
                ["--format", "benchflow-c40f5ef8"] => {
                    crate::import::benchflow::trial(&read_file(path)?)?
                }
                _ => return Err(usage()),
            };
            let (id, number) = history()?.save_import(&checked)?;
            let mut text =
                format!("Imported #{number} · {id}\nRead only · rerun and regrade unavailable");
            if checked.document.source.simulated == Some(true) {
                text.push_str("\nSimulated");
            }
            for reason in &checked.reasons {
                write!(text, "\nNo comparison · {}", inert(reason)).unwrap();
            }
            Ok(Report::complete(
                json!({"run":id,"number":number}),
                json!({"report":checked,"replay":false,"regrade":false,"comparable":checked.comparable()}),
                text,
            ))
        }
        ["export", name, rest @ ..] => {
            let (set, format) = match rest {
                ["--grade-set", "original", flags @ ..] => (None, flags),
                ["--grade-set", id, flags @ ..] => (Some(id.parse().map_err(|_| usage())?), flags),
                flags => (None, flags),
            };
            let markdown = match format {
                [] | ["--format", "json"] => false,
                ["--format", "markdown"] if json_flag.is_none() => true,
                _ => return Err(usage()),
            };
            let db = history()?;
            let id = db.resolve_run(name)?;
            let doc = db.public_report(id, set)?;
            let raw = store::encode(&doc)?;
            Ok(Report::complete(
                json!({"run":id}),
                json!(doc),
                if markdown { doc.markdown() } else { raw },
            ))
        }
        ["show", args @ ..] => runs::show(args),
        ["compare", args @ ..] => runs::compare(args),
        ["pilot", "show", name] => {
            let db = history()?;
            let id = db.resolve_run(name)?;
            let h = db.pilot_history(id)?;
            Ok(Report::complete(json!({"run":id}), json!(h), h.text()))
        }
        ["list"] => runs::list(),
        ["request", "stop", key] => runs::stop(key),
        ["request", "show", key] => runs::request(key),
        ["pack", args @ ..] => manage::registry(args),
        ["grant", args @ ..] => manage::grants(args),
        ["draft", args @ ..] => manage::drafts(args),
        _ => match crate::parse(&args.iter().map(OsString::from).collect::<Vec<_>>()) {
            Ok(crate::Command::Help) => Ok(Report::complete(
                json!({}),
                json!({"help":HELP}),
                HELP.into(),
            )),
            Ok(crate::Command::Interactive(_)) if json_flag.is_some() => Err(usage()),
            Ok(crate::Command::Interactive(_)) => Err(Problem::invalid(
                "terminal",
                "Interactive mode needs the mdbench terminal package. Build with cargo build --features tui.",
            )),
            Err(message) => Err(Problem::invalid("arguments", message)),
        },
    }
}

/// Cover CLI dispatch and the short interval before the native host takes over.
#[derive(Default)]
pub struct Interrupts {
    pub flag: Arc<AtomicBool>,
    handlers: Vec<signal_hook::SigId>,
}

impl Interrupts {
    pub fn listen() -> io::Result<Self> {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
        let mut guard = Self::default();
        for signal in [SIGINT, SIGHUP, SIGTERM] {
            guard
                .handlers
                .push(signal_hook::flag::register(signal, guard.flag.clone())?);
        }
        Ok(guard)
    }
}

impl Drop for Interrupts {
    fn drop(&mut self) {
        for handler in self.handlers.drain(..) {
            signal_hook::low_level::unregister(handler);
        }
    }
}
