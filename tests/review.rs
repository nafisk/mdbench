use mdbench::{
    draft::{Conditions, Draft, Setup},
    identity::{ActivityId, Digest},
    input::{Root, Skill, Snapshot},
    pack::{CheckKind, Pack, registry::Action},
    plan::{Preview, review::Error},
    policy::{Denial, Field, Projection, Scope, Settings},
    store::Store,
};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

struct Fixture {
    home: PathBuf,
    pack: Pack,
    draft: Draft,
    skill: Skill,
    id: ActivityId,
}
impl Fixture {
    fn new() -> Self {
        let id = ActivityId::new().unwrap();
        let home = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{id}"));
        fs::DirBuilder::new().mode(0o700).create(&home).unwrap();
        let root = Root::open(&Path::new("packs/cli-maintenance").canonicalize().unwrap()).unwrap();
        let pack = Pack::load(&root, None).unwrap();
        let draft = Draft::select(
            &[&pack],
            Setup {
                conditions: Conditions::Compare,
                ..Setup::default()
            },
            |_, _| true,
        )
        .unwrap();
        fs::write(home.join("source.md"), "saved instruction").unwrap();
        let skill = Skill::Reviewed(Root::open(&home).unwrap().skill("source.md", &[]).unwrap());
        let f = Self {
            home,
            pack,
            draft,
            skill,
            id,
        };
        f.db().install_pack(&f.pack).unwrap();
        f
    }
    fn db(&self) -> Store {
        Store::open(&self.home.join("db")).unwrap()
    }
    fn plan(&self, settings: Settings) -> Result<Digest, Error> {
        self.db().save_plan(
            self.id,
            &self.draft,
            &self.pack,
            &self.skill,
            &Preview::default(),
            settings,
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.home).unwrap();
    }
}
fn mixed() -> Settings {
    let mut s = Settings {
        budget: 7,
        ..Settings::default()
    };
    s.execution.retries = 1;
    let mut judge = s.execution.clone();
    judge.model = "recorded-judge".into();
    s.projection = Some(Projection {
        producer: "execution".into(),
        recipient: judge.recipient.clone(),
        model: judge.model.clone(),
        fields: [Field::Answer, Field::PublicChecks].into(),
        redaction: "public-v1".into(),
        bytes: 16384,
    });
    s.judge = Some(judge);
    s
}

#[test]
fn canonical_plan_binds_future_recipient_and_projection_without_spending() {
    let f = Fixture::new();
    let settings = mixed();
    let mut deterministic = settings.clone();
    deterministic.judge = None;
    deterministic.projection = None;
    let plan = f.plan(deterministic.clone()).unwrap();
    assert_eq!(plan, f.plan(deterministic).unwrap());
    let review = f.db().review(plan).unwrap();
    assert_eq!(review.id().unwrap(), plan);
    assert_eq!(review.estimate.execution_attempts, 40);
    assert_eq!(review.estimate.judge_attempts, 0);
    assert_eq!(review.estimate.budget, 7);
    let mixed_estimate = settings.estimate(&review.candidate, 10).unwrap();
    assert_eq!(mixed_estimate.execution_attempts, 40);
    assert_eq!(mixed_estimate.judge_attempts, 40);
    assert_eq!(mixed_estimate.budget, 7);
    assert_eq!(f.plan(settings), Err(Error::Denied(Denial::InvalidScope)));
    assert!(f.db().history().unwrap().is_empty());
}

#[test]
fn moved_or_changed_source_never_replaces_reviewed_bytes() {
    let f = Fixture::new();
    let id = f.plan(Settings::default()).unwrap();
    fs::rename(f.home.join("source.md"), f.home.join("other.md")).unwrap();
    fs::write(f.home.join("source.md"), "new bytes").unwrap();
    let db = f.db();
    let files = db.reviewed_files(id).unwrap();
    assert_eq!(files["SKILL.md"], "saved instruction");
    let new = Skill::Reviewed(Snapshot::paste(&b"new bytes"[..]).unwrap());
    let next = f
        .db()
        .save_plan(
            f.id,
            &f.draft,
            &f.pack,
            &new,
            &Preview::default(),
            Settings::default(),
        )
        .unwrap();
    assert_ne!(next, id);
    assert_eq!(
        db.review(id).unwrap().candidate.suite(),
        db.review(next).unwrap().candidate.suite()
    );
}

#[test]
fn approval_is_specific_to_current_revision_settings_and_scope() {
    let f = Fixture::new();
    let original = f.plan(Settings::default()).unwrap();
    let mut changed = Settings::default();
    changed.execution.recipient = "other".into();
    let new = f.plan(changed).unwrap();
    assert_ne!(new, original);
    let mut scope = Scope {
        plan: original,
        expires_at: 100,
        revoked: false,
        ceiling: 0,
    };
    let mut db = f.db();
    assert!(db.check_review(original, original, &scope, 99).is_ok());
    assert_eq!(
        db.check_review(new, original, &scope, 10),
        Err(Error::Denied(Denial::Stale))
    );
    assert_eq!(
        db.check_review(original, original, &scope, 100),
        Err(Error::Denied(Denial::Expired))
    );
    scope.revoked = true;
    assert_eq!(
        db.check_review(original, original, &scope, 10),
        Err(Error::Denied(Denial::Revoked))
    );
    scope.revoked = false;
    db.notify_case(
        f.pack.case_revision("retry-budget").unwrap(),
        Action::Quarantine,
        "leak",
    )
    .unwrap();
    assert_eq!(
        db.check_review(original, original, &scope, 10),
        Err(Error::Stale)
    );
}

#[test]
fn unsafe_settings_are_not_stored_or_echoed() {
    let f = Fixture::new();
    let marker = "synthetic-hidden-plan-marker";
    let mut s = Settings::default();
    s.execution.agent = format!("API_KEY={marker}");
    let error = f.plan(s).unwrap_err();
    assert!(!format!("{error:?}").contains(marker));
    for file in fs::read_dir(f.home.join("db")).unwrap() {
        assert!(
            !fs::read(file.unwrap().path())
                .unwrap()
                .windows(marker.len())
                .any(|b| b == marker.as_bytes())
        );
    }
}

#[test]
fn mixed_checks_bind_future_disclosure_fields() {
    let f = Fixture::new();
    let manifest = f.pack.manifest();
    for a in &manifest.assets {
        let to = f.home.join(&a.path);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, f.pack.review_asset(&a.path).unwrap()).unwrap();
    }
    let mut data = serde_json::to_value(manifest).unwrap();
    for case in data["cases"].as_array_mut().unwrap() {
        case["checks"][0]["kind"] = "combined".into();
    }
    fs::write(f.home.join("pack.json"), data.to_string()).unwrap();
    let pack = Pack::load(&Root::open(&f.home).unwrap(), None).unwrap();
    let mut options = Preview::default();
    options.capabilities.checks.push(CheckKind::Combined);
    let draft = Draft::select(&[&pack], f.draft.setup().clone(), |_, _| true).unwrap();
    let mut db = f.db();
    db.install_pack(&pack).unwrap();
    let mut save = |settings| db.save_plan(f.id, &draft, &pack, &f.skill, &options, settings);
    let original = save(mixed()).unwrap();
    let mut changed = mixed();
    changed
        .projection
        .as_mut()
        .unwrap()
        .fields
        .insert(Field::Patch);
    assert_ne!(original, save(changed).unwrap());
    let mut bad = mixed();
    bad.projection.as_mut().unwrap().recipient = "elsewhere".into();
    assert_eq!(save(bad), Err(Error::Denied(Denial::InvalidScope)));
    let review = db.review(original).unwrap();
    assert_eq!(review.estimate.judge_attempts, 40);
    assert_eq!(review.estimate.execution_attempts, 40);
    assert_eq!(review.estimate.budget, 7);
    assert_ne!(
        review.candidate.suite(),
        mdbench::plan::prepare(&f.draft, &f.pack, &f.skill, &Preview::default())
            .unwrap()
            .suite()
    );
}

#[test]
fn a_new_draft_revision_invalidates_earlier_consent() {
    let mut f = Fixture::new();
    let approved = f.plan(Settings::default()).unwrap();
    let mut settings = Settings::default();
    settings.execution.resources.seconds += 1;
    assert_ne!(f.plan(settings).unwrap(), approved);
    f.draft.remove("empty-input").unwrap();
    assert_eq!(f.plan(Settings::default()), Err(Error::Stale));
    let db = rusqlite::Connection::open(f.home.join("db/history.db")).unwrap();
    let text = serde_json::to_string(&f.draft).unwrap();
    db.execute(
        "INSERT INTO drafts VALUES(?1,?2,?3,?4)",
        rusqlite::params![
            f.id.to_string(),
            f.draft.revision() as i64,
            Digest::document(text.as_bytes()).to_string(),
            text
        ],
    )
    .unwrap();
    let scope = Scope {
        plan: approved,
        expires_at: 20,
        revoked: false,
        ceiling: 0,
    };
    assert_eq!(
        f.db().check_review(approved, approved, &scope, 10),
        Err(Error::Stale)
    );
}
