use mdbench::{
    evidence::{Artifact, Audience, Error, Kind, Scope, State, Summary},
    identity::{ActivityId, Digest},
    report,
    store::Store,
};
use rusqlite::{Connection, params};
use std::fs;

fn scope() -> Scope {
    Scope {
        job: ActivityId::new().unwrap(),
        trial: ActivityId::new().unwrap(),
    }
}
struct Db(std::path::PathBuf);
impl Db {
    fn new() -> Self {
        Self(
            std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(format!("mdbench-{}", ActivityId::new().unwrap())),
        )
    }
    fn store(&self) -> Store {
        Store::open(&self.0).unwrap()
    }
    fn check(&self) {
        for file in fs::read_dir(&self.0).unwrap() {
            let bytes = fs::read(file.unwrap().path()).unwrap();
            assert!(!String::from_utf8_lossy(&bytes).contains("hidden-marker"));
        }
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn missing_redacted_truncated_and_hidden_data_are_never_gradable() {
    let folder = Db::new();
    let mut db = folder.store();
    let trial = scope();
    for (body, limit, state) in [
        (None, 512, State::Missing),
        (Some("API_KEY=hidden-marker"), 512, State::Redacted),
        (
            Some(r#"{"api\u005fkey":"hidden-marker"}"#),
            512,
            State::Redacted,
        ),
        (Some("hidden-marker\x1b[2J"), 512, State::Redacted),
        (Some("hidden-marker patch beyond cap"), 10, State::Truncated),
    ] {
        let item = Artifact::patch(trial, body, limit);
        let id = db.retain(&item).unwrap();
        assert_eq!(
            db.required(trial, id, Kind::Patch),
            Err(Error::Incomplete(state))
        );
        let view = db
            .view_artifact(trial, id, Audience::Reviewer, 1024)
            .unwrap();
        assert_eq!(view.state, state);
        assert!(view.text.is_none());
    }
    let hidden = db.retain(&Artifact::hidden_input(trial)).unwrap();
    let reason = db
        .reason(trial, &[hidden], "hidden-marker was expected")
        .unwrap();
    let derived = db.retain(&reason).unwrap();
    assert_eq!(
        db.required(trial, derived, Kind::Reason),
        Err(Error::Restricted)
    );
    for audience in [Audience::Public, Audience::Reviewer, Audience::Restricted] {
        let view = db.view_artifact(trial, derived, audience, 512).unwrap();
        assert_eq!(report::artifact(&view), "[withheld]");
    }
    folder.check();
    drop(db);
    folder.check();
}

#[test]
fn full_evidence_survives_short_displays_and_public_views_hide_details() {
    let folder = Db::new();
    let mut db = folder.store();
    let trial = scope();
    let body = "A🦀 escaped\rvalue";
    let item = Artifact::answer(trial, Some(body), 100);
    let id = db.retain(&item).unwrap();
    let view = db.view_artifact(trial, id, Audience::Reviewer, 2).unwrap();
    assert_eq!(view.state, State::Complete);
    assert_eq!(report::artifact(&view), "\"A\"  [excerpt]");
    assert_eq!(db.required(trial, id, Kind::Answer).unwrap(), body);
    assert_eq!(db.required(trial, id, Kind::Patch), Err(Error::WrongKind));
    for other in [
        Scope {
            job: scope().job,
            ..trial
        },
        Scope {
            trial: scope().trial,
            ..trial
        },
    ] {
        assert_eq!(db.required(other, id, Kind::Answer), Err(Error::WrongScope));
        assert!(db.reason(other, &[id], "wrong trial").is_err());
    }
    let reason = db.reason(trial, &[id], "private details").unwrap();
    let explanation = db.retain(&reason).unwrap();
    for key in [id, explanation] {
        let public = db
            .view_artifact(trial, key, Audience::Public, 1024)
            .unwrap();
        assert_eq!(public.state, State::Withheld);
        assert!(public.text.is_none());
    }
    let summary = db
        .retain(&Artifact::public_summary(trial, Summary::Different))
        .unwrap();
    let view = db
        .view_artifact(trial, summary, Audience::Public, 1024)
        .unwrap();
    assert!(report::artifact(&view).contains("differed"));
    let full = db
        .view_artifact(trial, id, Audience::Reviewer, 200)
        .unwrap();
    assert!(!report::artifact(&full).contains('\r'));
    assert_eq!(db.retain(&item).unwrap(), id);
}

#[test]
fn missing_or_changed_evidence_cannot_be_substituted() {
    let folder = Db::new();
    let mut db = folder.store();
    let trial = scope();
    let item = Artifact::observation(trial, "measured", 64);
    let id = db.retain(&item).unwrap();
    let sql = Connection::open(folder.0.join("history.db")).unwrap();
    sql.execute(
        "UPDATE artifacts SET body=?1 WHERE id=?2",
        params!["tampered", id.to_string()],
    )
    .unwrap();
    assert_eq!(
        db.required(trial, id, Kind::Observation),
        Err(Error::Changed)
    );
    assert!(db.view_artifact(trial, id, Audience::Reviewer, 3).is_err());
    assert_eq!(db.retain(&item), Err(Error::Changed));
    assert!(
        db.required(trial, Digest::text("absent"), Kind::Observation)
            .is_err()
    );
}

#[test]
fn duplicate_json_keys_cannot_hide_sensitive_values() {
    let folder = Db::new();
    let mut db = folder.store();
    let trial = scope();
    for raw in [
        r#"{"a":{"api\u005fkey":"hidden-marker"},"a":"ok"}"#,
        r#"{"k":"sk\u002d1234567890abcdef","k":"ok"}"#,
        r#"{"k":"\u001b[2Jhidden-marker","\u006b":"ok"}"#,
    ] {
        let artifact = Artifact::answer(trial, Some(raw), 1024);
        let id = db.retain(&artifact).unwrap();
        assert_eq!(
            db.required(trial, id, Kind::Answer),
            Err(Error::Incomplete(State::Redacted))
        );
    }
    assert_eq!(
        Artifact::answer(trial, Some(r#"{"a":[1,true,"ok"]}"#), 1024).state(),
        State::Complete
    );
    folder.check();
    drop(db);
    folder.check();
}
