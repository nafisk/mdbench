use super::*;
use crate::{
    draft::{Edit, EditError},
    pack::registry::Action,
};
use serde_json::Value;

pub(super) fn directory(path: &str) -> Result<Root> {
    let (root, name) = literal(path)?;
    Ok(root.directory(&name)?)
}

pub(super) fn operator_document(path: &str) -> Result<String> {
    let denied = || {
        Problem::invalid(
            "operator",
            "Use a private operator file outside the project and input root, from a trusted local session.",
        )
    };
    let path = Path::new(path);
    let cwd = env::current_dir().map_err(|_| denied())?;
    if !path.is_absolute()
        || path.starts_with(&cwd)
        || path.starts_with(input_root()?)
        || [
            "CI",
            "GITHUB_ACTIONS",
            "GITLAB_CI",
            "BUILDKITE",
            "JENKINS_URL",
        ]
        .iter()
        .any(|s| env::var_os(s).is_some())
    {
        return Err(denied());
    }
    let parent = Root::open(path.parent().ok_or_else(denied)?).map_err(|_| denied())?;
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(denied)?;
    parent.operator_file(name).map_err(|_| denied())
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NoticeRequest {
    case: Digest,
    reason: String,
}

pub(super) fn registry(args: &[&str]) -> Result<Report> {
    let mut db = history()?;
    match args {
        ["list"] => {
            let active = db.installed()?;
            let mut text = format!("{} installed packs", active.len());
            for pack in &active {
                write!(
                    text,
                    "\n{}  {}  {}",
                    inert(&pack.source),
                    inert(&pack.release),
                    pack.revision
                )
                .unwrap();
            }
            Ok(Report::complete(json!({}), json!({"packs":active}), text))
        }
        [op @ ("add" | "update"), path] => {
            let pack = Pack::load(&directory(path)?, None).map_err(|_| {
                Problem::invalid("pack", "Check the manifest and referenced files.")
            })?;
            let m = pack.manifest();
            if m.source == BUILTIN || m.source == "cli-maintenance" {
                return Err(Problem::invalid(
                    "reserved",
                    "Choose a distinct source for the local pack.",
                ));
            }
            db.install_if(&pack, Some(*op == "update"))
                .map_err(|e| match e {
                    store::Error::Missing => Problem::invalid(
                        "pack_state",
                        "Use add for a new source and update for an installed source.",
                    ),
                    _ => e.into(),
                })?;
            Ok(Report::complete(
                json!({"pack":pack.revision()}),
                json!({
                    "source":m.source,"release":m.release,"cached":m.terms.cache,
                    "cases":m.cases.iter().map(|case|json!({"id":case.id,"revision":pack.case_revision(&case.id)})).collect::<Vec<_>>()
                }),
                format!("Installed {}  {}", inert(&m.source), pack.revision()),
            ))
        }
        ["remove", name] if *name != BUILTIN => {
            input::check_text(name)?;
            db.remove_pack(name)?;
            Ok(Report::complete(
                json!({}),
                json!({"removed":name}),
                format!("Removed {}", inert(name)),
            ))
        }
        [op @ ("retire" | "quarantine"), "--file", file] => {
            let request: NoticeRequest = serde_json::from_str(&operator_document(file)?)
                .map_err(|_| Problem::invalid("notice", "Supply a case digest and a reason."))?;
            let action = if *op == "retire" {
                Action::Retire
            } else {
                Action::Quarantine
            };
            db.case_notices(request.case)?;
            let n = db.notify_case(request.case, action, &request.reason)?;
            Ok(Report::complete(
                json!({"notice":n,"case":request.case}),
                json!({"action":op}),
                format!("Recorded {op} notice {n}"),
            ))
        }
        _ => Err(usage()),
    }
}

pub(super) fn lifecycle(db: &Store, draft: &Draft) -> Result<Vec<Value>> {
    let mut events = vec![];
    for item in draft.rows() {
        if let Some(pin) = item.origin {
            for notice in db.case_notices(pin)? {
                events.push(
                    json!({"id":item.id,"revision":pin,"affected":notice.affected,
                    "action":if notice.action==Action::Retire{"retired"}else{"quarantined"},
                    "reason":notice.reason,"replacements":db.successors(notice.affected)?}),
                );
            }
        }
    }
    Ok(events)
}

fn change(args: &[&str]) -> Result<Edit> {
    let count = |s: &str| draft::count(s).map_err(select_error);
    let custom = |file: &str| {
        serde_json::from_str(&read_file(file)?).map_err(|_| {
            Problem::invalid(
                "edit",
                "Supply a custom assignment, setup and checks as JSON.",
            )
        })
    };
    Ok(match args {
        ["--case", n, "--file", file] => Edit::Change(count(n)?, custom(file)?),
        ["--add", name, "--file", file] => Edit::Add(name.to_string(), custom(file)?),
        ["--remove", n] => Edit::Remove(count(n)?),
        ["--case", n, "--replace", name] => Edit::Replace(count(n)?, name.to_string()),
        ["--tests", n] => Edit::Resize(count(n)?),
        _ => return Err(usage()),
    })
}

pub(super) fn drafts(args: &[&str]) -> Result<Report> {
    let mut db = history()?;
    let [op, id, rest @ ..] = args else {
        return Err(usage());
    };
    let id = id.parse().map_err(|_| usage())?;
    let draft = match (*op, rest) {
        ("show", []) => db.draft(id, None)?,
        ("show", ["--at-revision", rev]) => {
            db.draft(id, Some(rev.parse().map_err(|_| usage())?))?
        }
        ("edit", ["--at-revision", rev, edit @ ..]) => db
            .edit_draft(id, rev.parse().map_err(|_| usage())?, change(edit)?)
            .map_err(|e| match e {
                EditError::Store(e) => e.into(),
                EditError::Stale => {
                    Problem::invalid("stale", "Reload the draft and edit its current revision.")
                }
                EditError::Draft(draft::Error::Available(n)) => {
                    select_error(draft::Error::Available(n))
                }
                EditError::Draft(_) => Problem::invalid(
                    "edit",
                    "Check the case number, allowed size and custom fields.",
                ),
                EditError::Ineligible => Problem::invalid("inactive", "Choose an active case."),
            })?,
        _ => return Err(usage()),
    };
    let mut text = format!(
        "Draft {id} · revision {} · {} tests",
        draft.revision(),
        draft.rows().len()
    );
    for (i, item) in draft.rows().iter().enumerate() {
        write!(
            text,
            "\n{:02}  {}{}",
            i + 1,
            inert(&item.title),
            if item.custom.is_some() {
                "  (edited)"
            } else {
                ""
            }
        )
        .unwrap();
    }
    let notices = lifecycle(&db, &draft)?;
    if !notices.is_empty() {
        write!(text, "\nNotices {}", json!(notices)).unwrap();
    }
    Ok(Report::complete(
        json!({"draft":id}),
        json!({
            "revision":draft.revision(),"source":draft.source(),"label":draft.label(),
            "count":draft.rows().len(),"cases":draft.rows(),"notices":notices
        }),
        text,
    ))
}
