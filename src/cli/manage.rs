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
    use std::os::unix::fs::MetadataExt;
    let cwd = env::current_dir().map_err(|_| denied())?;
    let inputs = input_root()?;
    // macOS may accept another spelling for a directory. Compare the
    // opened identities as well as the literal paths before reading policy.
    let identity = |p: &Path| {
        Root::open(p)
            .and_then(|r| r.identity())
            .map_err(|_| denied())
    };
    let protected = [identity(&inputs)?, identity(&cwd)?];
    for dir in path.ancestors().skip(1) {
        let info = dir.symlink_metadata().map_err(|_| denied())?;
        if !info.is_dir()
            || (info.mode() & 0o022 != 0 && info.mode() & 0o1000 == 0)
            || (dir.parent().is_some() && protected.contains(&identity(dir)?))
        {
            return Err(denied());
        }
    }
    if !path.is_absolute()
        || path.starts_with(&cwd)
        || path.starts_with(inputs)
        || crate::policy::grant::untrusted_job()
        || path
            .ancestors()
            .skip(1)
            .any(|p| p.join(".git").exists() || p.join("pack.json").exists())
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
            if matches!(
                m.source.as_str(),
                BUILTIN
                    | "cli-maintenance"
                    | crate::judge::SOURCE
                    | "cli-judged"
                    | crate::author::SOURCE
                    | "cli-authoring"
            ) {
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
        ["remove", name] if !matches!(*name, BUILTIN | crate::judge::SOURCE) => {
            input::check_text(name)?;
            db.remove_pack(name)?;
            Ok(Report::complete(
                json!({}),
                json!({"removed":name}),
                format!("Removed {}", inert(name)),
            ))
        }
        [op @ ("retire" | "quarantine"), "--file", file] => {
            if Path::new(file).starts_with(history_path()?) {
                return Err(Problem::invalid(
                    "operator",
                    "Keep lifecycle notices outside history.",
                ));
            }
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
    if args == ["list"] {
        let rows = db.author_drafts()?;
        let text = if rows.is_empty() {
            "No saved generated drafts.".into()
        } else {
            rows.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        };
        return Ok(Report::complete(json!({}), json!({"drafts":rows}), text));
    }
    let [op, id, rest @ ..] = args else {
        return Err(usage());
    };
    let id = id.parse().map_err(|_| usage())?;
    if db.author_drafts()?.contains(&id) {
        return authoring::draft(&db, id, op, rest);
    }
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
    let mut cases = json!(draft.rows());
    for row in cases.as_array_mut().ok_or(store::Error::Corrupt)? {
        if let Some(custom) = row["custom"].as_object_mut() {
            let present = custom.remove("expected").is_some_and(|v| !v.is_null());
            custom.insert("expected_present".into(), json!(present));
        }
    }
    Ok(Report::complete(
        json!({"draft":id}),
        json!({
            "revision":draft.revision(),"source":draft.source(),"label":draft.label(),
            "count":draft.rows().len(),"cases":cases,"masked":["custom_expected"],"notices":notices
        }),
        text,
    ))
}

pub(super) fn grants(args: &[&str]) -> Result<Report> {
    use crate::policy::grant::{Policy, untrusted_job};
    let denied = || {
        Problem::invalid(
            "grant",
            "Check the exact local simulation policy, its private operator directory and its expiry.",
        )
    };
    if untrusted_job() {
        return Err(denied());
    }
    let mut db = history()?;
    match args {
        ["template", plan] => {
            let plan = plan.parse().map_err(|_| usage())?;
            let policy = if let Some(author) = db.author_plan(plan)? {
                db.author_policy(&author)?
            } else {
                let review = db.review(plan)?;
                if !crate::runtime::supports(&review) || review.settings.budget != 0 {
                    return Err(denied());
                }
                db.grant_policy(plan, &review)?
            };
            Ok(Report::complete(
                json!({"plan":plan}),
                json!({"policy":policy}),
                serde_json::to_string_pretty(&policy).map_err(|_| denied())?,
            ))
        }
        ["apply", "--file", file] => {
            let path = Path::new(file);
            if path.parent() != Some(&history_path()?.join("operator")) {
                return Err(denied());
            }
            let text = operator_document(file)?;
            let policy: Policy = serde_json::from_str(&text).map_err(|_| denied())?;
            // A changed working directory must not turn a file in the original
            // evaluated tree into operator authority.
            for parent in path
                .ancestors()
                .skip(1)
                .take_while(|p| p.parent().is_some())
            {
                let identity = Root::open(parent)?.identity()?;
                if policy.input_roots.contains(&identity) {
                    return Err(denied());
                }
            }
            let plan = policy.plan;
            let expires = policy.expires;
            let grant = db.apply_grant(policy).map_err(|_| denied())?;
            Ok(Report::complete(
                json!({"grant":grant,"plan":plan}),
                json!({"expires":expires,"ceiling":0}),
                format!("Local simulation grant {grant}\nExpires {expires}"),
            ))
        }
        ["revoke", id] => {
            let grant = id.parse().map_err(|_| usage())?;
            db.revoke_grant(grant)?;
            Ok(Report::complete(
                json!({"grant":grant}),
                json!({"revoked":true}),
                format!("Revoked grant {grant}"),
            ))
        }
        _ => Err(usage()),
    }
}
