use super::*;
use crate::{
    draft::{Conditions, Draft, Setup},
    input::{Root, Skill, Snapshot},
    plan::Preview,
    policy::Settings,
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn id() -> ActivityId {
    ActivityId::new().unwrap()
}

pub(crate) struct Fixture {
    pub(crate) dir: PathBuf,
    pub(crate) db: Store,
    pub(crate) request: Request,
}
impl Fixture {
    pub(crate) fn new() -> Self {
        Self::with_setup(Setup {
            conditions: Conditions::Compare,
            ..Setup::default()
        })
    }
    pub(crate) fn with_setup(setup: Setup) -> Self {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", id()));
        let mut db = Store::open(&dir).unwrap();
        let root = Root::open(&Path::new("packs/cli-maintenance").canonicalize().unwrap()).unwrap();
        let pack = Pack::load(&root, Some(bundled_revision())).unwrap();
        db.install_pack(&pack).unwrap();
        let draft = Draft::select(&[&pack], setup, |_, _| true).unwrap();
        let skill = Skill::Reviewed(Snapshot::paste(&b"unique reviewed instruction"[..]).unwrap());
        let plan = db
            .save_plan(
                id(),
                &draft,
                &pack,
                &skill,
                &Preview::default(),
                Settings::default(),
            )
            .unwrap();
        let request = Request {
            plan,
            approval: plan,
            grant: id(),
            run: id(),
            case: "export-flags".into(),
            condition: 0,
            repetition: 1,
            phase: Phase::Execution,
            owner: id(),
            key: id(),
        };
        db.db
            .execute(
                "INSERT INTO stage_grants VALUES(?1,?2,?3,?4,0,1,0,0,?5)",
                params![
                    request.grant.to_string(),
                    plan.to_string(),
                    i64::from(rustix::process::geteuid().as_raw()),
                    i64::MAX,
                    db.partition().unwrap().to_string()
                ],
            )
            .unwrap();
        Self { dir, db, request }
    }
    fn reserve(&mut self) -> Scope {
        self.request.key = id();
        let job = self.db.reserve(&self.request, None).unwrap().id;
        Scope { job, trial: id() }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).unwrap();
    }
}

#[test]
fn contexts_contain_only_the_selected_case_and_condition() {
    let mut f = Fixture::new();
    let review = f.db.review(f.request.plan).unwrap();
    for (i, name) in ["export-flags", "conflicting-rows"].iter().enumerate() {
        f.request.case = name.to_string();
        f.request.condition = i;
        f.request.run = id();
        let context =
            f.db.context(&f.request, &review, review.candidate.conditions()[i])
                .unwrap();
        assert!(context.simulated);
        assert!(context.inputs.keys().all(|k| k == "environment.md"
            || (k.starts_with(&format!("{name}/")) && !k.contains("private/"))));
        assert_eq!(context.instructions.is_empty(), i == 1);
        let text = serde_json::to_string(&context).unwrap();
        assert!(!text.contains("records.json") && !text.contains("reference.patch"));
        assert_eq!(text.contains("unique reviewed instruction"), i == 0);
        let scope = f.reserve();
        let result =
            f.db.recorded_trial(&f.request, scope.job, scope.trial)
                .unwrap();
        assert!(result.simulated);
        let grade = result.grade.unwrap();
        assert!(grade.simulated);
        assert_eq!(grade.checks.len(), 6);
        assert_eq!(
            grade.checks.iter().map(|c| c.points).sum::<u8>(),
            grade.score
        );
        let answer = f.db.required(scope, result.answer, Kind::Patch).unwrap();
        assert!(answer.starts_with("--- a/"));
        assert!(
            f.db.required(scope, result.evidence.unwrap(), Kind::Observation)
                .is_ok()
        );
        assert!(f.db.recorded_trial(&f.request, scope.job, id()).is_err());
    }
    let (completed,judged,charges):(i64,i64,i64)=f.db.db.query_row(
        "SELECT count(*),sum(stage='judging'),sum(charged) FROM stage_attempts WHERE state='completed'",
        [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!((completed, judged, charges), (2, 0, 0));
}

#[test]
fn recorded_zero_is_scored_incomplete_observations_are_not() {
    let mut f = Fixture::new();
    let mut observations: Value = serde_json::from_str(OBSERVATIONS).unwrap();
    for value in observations["export-flags"]["examples"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        *value = json!(["wrong type"]);
    }
    let scope = f.reserve();
    let wrong =
        "--- a/export.py\n+++ b/export.py\n@@ -1,1 +1,2 @@\n def parse(args):\n+    return []\n";
    let answers = json!({"export-flags":wrong});
    observations["export-flags"]["answer"] = json!(Digest::bytes(wrong.as_bytes()));
    let result =
        f.db.play(
            &f.request,
            scope,
            &answers.to_string(),
            &observations.to_string(),
        )
        .unwrap();
    let grade = result.grade.unwrap();
    assert_eq!(grade.score, 0);
    assert_eq!(grade.checks.iter().filter(|c| c.locked).count(), 2);
    f.request.case = "retry-budget".into();
    let scope = f.reserve();
    observations["retry-budget"]["examples"]
        .as_object_mut()
        .unwrap()
        .remove("cap");
    let unscored =
        f.db.play(&f.request, scope, ANSWERS, &observations.to_string())
            .unwrap();
    assert_eq!(unscored.capture, State::Complete);
    assert!(unscored.grade.is_none());
    assert!(f.db.required(scope, unscored.answer, Kind::Patch).is_ok());
}

#[test]
fn missing_or_unsafe_outputs_are_unscored_and_never_retained() {
    let mut f = Fixture::new();
    for (case, body, state) in [
        ("export-flags", "{}", State::Missing),
        (
            "partial-writes",
            r#"{"partial-writes":"API_KEY=secret-marker-check"}"#,
            State::Redacted,
        ),
    ] {
        f.request.case = case.into();
        let scope = f.reserve();
        let result = f.db.play(&f.request, scope, body, OBSERVATIONS).unwrap();
        assert_eq!(result.capture, state);
        assert!(result.evidence.is_none() && result.grade.is_none());
    }
    for file in fs::read_dir(&f.dir).unwrap() {
        let bytes = fs::read(file.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("secret-marker-check"));
    }
}

#[test]
fn all_recordings_have_declared_assertions_and_pinned_inputs() {
    let f = Fixture::new();
    let pack = f.db.pinned_pack(bundled_revision(), None).unwrap();
    for case in &pack.manifest().cases {
        let body = fixture::<String>(ANSWERS, &case.id).unwrap();
        let values: Observations = fixture(OBSERVATIONS, &case.id).unwrap();
        assert!(values.simulated);
        assert_eq!(values.answer, Digest::bytes(body.as_bytes()));
        let grade = assess(&pack, &case.id, &values).unwrap();
        assert!(grade.simulated && grade.score <= 10);
        if case.id == "conflicting-rows" {
            let order = grade.checks.iter().find(|c| c.check == "order").unwrap();
            assert_eq!((order.matched, order.examined, order.points), (2, 3, 0));
            assert_eq!(grade.score, 4);
        }
        for path in &case.private {
            assert_ne!(pack.review_asset(path), Some(body.as_str()));
        }
    }
    assert_eq!(
        Digest::document(ANSWERS.as_bytes()).to_string(),
        "8c7ef7111ea0c1a26fc5638776a26c5a18c8543df101ccdbbf0ad6f4406b8f82"
    );
    assert_eq!(
        Digest::document(OBSERVATIONS.as_bytes()).to_string(),
        "d4ea8a05ac1aa05afd05dc7cd859fe549f05ece8807bee1921cea06199214c7c"
    );
}

#[test]
fn the_answer_is_durable_before_grading() {
    let mut f = Fixture::new();
    let scope = f.reserve();
    f.db.db
        .execute_batch(
            "CREATE TEMP TRIGGER fail_grade BEFORE INSERT ON trial_grades
        BEGIN SELECT RAISE(ABORT,'test fault'); END;",
        )
        .unwrap();
    assert!(
        f.db.recorded_trial(&f.request, scope.job, scope.trial)
            .is_err()
    );
    let reopened = Store::open(&f.dir).unwrap();
    let answer: String = reopened
        .db
        .query_row(
            "SELECT answer FROM trial_outputs WHERE job=?1",
            [scope.job.to_string()],
            |r| r.get(0),
        )
        .unwrap();
    assert!(
        reopened
            .required(scope, answer.parse().unwrap(), Kind::Patch)
            .is_ok()
    );
    assert_eq!(
        reopened
            .db
            .query_row("SELECT count(*) FROM trial_grades", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn locked_improvements_do_not_require_observations() {
    let f = Fixture::new();
    let pack = f.db.pinned_pack(bundled_revision(), None).unwrap();
    let mut obs: Value = serde_json::from_str(OBSERVATIONS).unwrap();
    for (case, score) in [("unicode-labels", Some(6)), ("export-flags", None)] {
        obs[case]["structural"] = json!({});
        let values = fixture(&obs.to_string(), case).unwrap();
        let grade = assess(&pack, case, &values).ok();
        assert_eq!(grade.as_ref().map(|g| g.score), score);
        if let Some(grade) = grade {
            let missed: Vec<_> = grade
                .checks
                .iter()
                .filter(|c| c.points == 0 && !c.locked)
                .map(|c| c.check.as_str())
                .collect();
            assert_eq!(missed, ["marks"]);
        }
    }
}

#[test]
fn authority_loss_releases_only_a_proven_unsent_reservation() {
    let mut f = Fixture::new();
    let scope = f.reserve();
    let other = Request {
        owner: id(),
        ..f.request.clone()
    };
    assert!(f.db.recorded_trial(&other, scope.job, scope.trial).is_err());
    let state = |db: &Store| {
        db.db
            .query_row(
                "SELECT state FROM stage_attempts WHERE id=?1",
                [scope.job.to_string()],
                |r| r.get::<_, String>(0),
            )
            .unwrap()
    };
    assert_eq!(state(&f.db), "reserved");
    f.db.db
        .execute("UPDATE stage_grants SET revoked=1", [])
        .unwrap();
    assert!(
        f.db.recorded_trial(&f.request, scope.job, scope.trial)
            .is_err()
    );
    assert_eq!(state(&f.db), "released");
    assert_eq!(
        f.db.db
            .query_row("SELECT count(*) FROM trial_outputs", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn a_trial_cannot_move_to_another_case() {
    let mut f = Fixture::new();
    let scope = f.reserve();
    f.db.recorded_trial(&f.request, scope.job, scope.trial)
        .unwrap();
    f.request.case = "conflicting-rows".into();
    let next = f.reserve();
    assert_eq!(
        f.db.recorded_trial(&f.request, next.job, scope.trial),
        Err(Error::Stale)
    );
    assert_eq!(
        f.db.db
            .query_row("SELECT count(*) FROM trial_outputs", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn recorded_trial_only_needs_assets_of_the_selected_case() {
    for (path, needed) in [
        ("conflicting-rows/task.md", false),
        ("export-flags/task.md", true),
        ("export-flags/private/records.json", true),
        ("environment.md", true),
    ] {
        let mut f = Fixture::with_setup(Setup {
            count: 1,
            conditions: Conditions::Compare,
            ..Setup::default()
        });
        f.db.db
            .execute_batch("DROP TRIGGER immutable_asset")
            .unwrap();
        assert_eq!(
            f.db.db
                .execute("UPDATE pack_files SET body='damaged' WHERE path=?1", [path])
                .unwrap(),
            1
        );
        if needed {
            assert!(f.db.reserve(&f.request, None).is_err(), "{path}");
        } else {
            let scope = f.reserve();
            let outcome =
                f.db.recorded_trial(&f.request, scope.job, scope.trial)
                    .unwrap();
            assert_eq!(outcome.grade.unwrap().score, 9);
        }
    }
}

#[test]
fn updated_file_metadata_cannot_replace_the_reviewed_case_pin() {
    let mut f = Fixture::new();
    let scope = f.reserve();
    let replacement = "different assignment";
    f.db.db
        .execute_batch("DROP TRIGGER immutable_asset")
        .unwrap();
    assert_eq!(f.db.db.execute(
        "UPDATE pack_files SET body=?1, size=?2, digest=?3 WHERE path='export-flags/task.md'",
        params![replacement, replacement.len() as i64, Digest::bytes(replacement.as_bytes()).to_string()],
    ).unwrap(), 1);
    assert_eq!(
        f.db.recorded_trial(&f.request, scope.job, scope.trial),
        Err(Error::Stale)
    );
}

#[test]
fn indexed_inputs_must_match_the_verified_manifest() {
    for query in [
        "INSERT INTO case_assets SELECT revision,'export-flags',path FROM pack_files WHERE path='conflicting-rows/task.md'",
        "DELETE FROM case_assets WHERE path='export-flags/task.md'",
        "DELETE FROM case_assets WHERE path='export-flags/private/records.json'",
    ] {
        let mut f = Fixture::new();
        let scope = f.reserve();
        f.db.db.execute(query, []).unwrap();
        assert_eq!(
            f.db.recorded_trial(&f.request, scope.job, scope.trial),
            Err(Error::Stale)
        );
    }
}

#[test]
fn a_validated_edit_cannot_reuse_a_bundled_answer() {
    let mut f = Fixture::new();
    let review = f.db.review(f.request.plan).unwrap();
    let pack = f.db.pinned_pack(bundled_revision(), None).unwrap();
    let mut draft = f.db.draft(review.draft, None).unwrap();
    draft
        .edit(
            "export-flags",
            crate::draft::Custom {
                assignment: "Changed task".into(),
                setup: "Changed setup".into(),
                expected: None,
                checks: vec!["a".into(), "b".into(), "c".into(), "d".into()],
                improvements: vec!["e".into(), "f".into()],
            },
        )
        .unwrap();
    let skill = Skill::Reviewed(Snapshot::paste(&b"reviewed"[..]).unwrap());
    let mut preview = Preview::default();
    let Err(crate::plan::Block::MissingValidation { subject, .. }) =
        crate::plan::prepare(&draft, &pack, &skill, &preview)
    else {
        panic!("validation missing")
    };
    preview
        .validations
        .insert(subject, Digest::text("validation"));
    let pin =
        f.db.save_plan(id(), &draft, &pack, &skill, &preview, Settings::default())
            .unwrap();
    f.request.plan = pin;
    f.request.approval = pin;
    f.db.db
        .execute("UPDATE stage_grants SET plan=?1", [pin.to_string()])
        .unwrap();
    let scope = f.reserve();
    assert_eq!(
        f.db.recorded_trial(&f.request, scope.job, scope.trial),
        Err(Error::Unsupported)
    );
    assert_eq!(
        f.db.db
            .query_row("SELECT count(*) FROM trial_outputs", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn unsafe_or_unbound_verifier_output_cannot_grade_an_answer() {
    let mut f = Fixture::new();
    for (case, field, value, expected) in [
        (
            "export-flags",
            "examples",
            json!({"alias":"API_KEY=obs-hidden-marker"}),
            State::Redacted,
        ),
        (
            "partial-writes",
            "examples",
            json!({"example":"\x1b[2J"}),
            State::Redacted,
        ),
        (
            "retry-budget",
            "answer",
            json!(Digest::text("another answer")),
            State::Complete,
        ),
        ("stream-resume", "simulated", json!(false), State::Complete),
    ] {
        f.request.case = case.into();
        let scope = f.reserve();
        let mut observations: Value = serde_json::from_str(OBSERVATIONS).unwrap();
        observations[case][field] = value;
        let outcome =
            f.db.play(&f.request, scope, ANSWERS, &observations.to_string())
                .unwrap();
        assert_eq!(outcome.observation, Some(expected));
        assert!(outcome.grade.is_none());
        let obs = outcome.evidence.unwrap();
        if expected == State::Redacted {
            assert_eq!(
                f.db.required(scope, obs, Kind::Observation),
                Err(evidence::Error::Incomplete(State::Redacted))
            );
        }
        assert!(
            f.db.view_artifact(scope, obs, evidence::Audience::Reviewer, 1024)
                .unwrap()
                .text
                .is_none()
        );
        assert!(f.db.required(scope, outcome.answer, Kind::Patch).is_ok());
    }
    for file in fs::read_dir(&f.dir).unwrap() {
        let bytes = fs::read(file.unwrap().path()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("obs-hidden-marker"));
    }
}

#[test]
fn expired_before_dispatch_is_released_and_late_grades_are_ignored() {
    for (trigger, reason, outputs) in [
        (
            "UPDATE stage_attempts SET reserved_at=reserved_at-60;",
            "Trial time limit exceeded.",
            0,
        ),
        (
            "CREATE TRIGGER expire AFTER INSERT ON trial_outputs BEGIN UPDATE stage_attempts SET reserved_at=reserved_at-60; END;",
            "Trial time limit exceeded.",
            1,
        ),
        (
            "CREATE TRIGGER withdraw AFTER INSERT ON trial_outputs BEGIN UPDATE stage_grants SET revoked=1; END;",
            "Grant revoked or expired.",
            1,
        ),
        (
            "CREATE TRIGGER quarantine AFTER INSERT ON trial_outputs BEGIN INSERT INTO notices(digest,quarantine,reason) SELECT digest,1,'Retest' FROM pack_members WHERE upstream='export-flags'; END;",
            "Case quarantined or no longer available.",
            1,
        ),
    ] {
        let mut f = Fixture::new();
        let scope = f.reserve();
        f.db.db.execute_batch(trigger).unwrap();
        assert_eq!(
            f.db.recorded_trial(&f.request, scope.job, scope.trial),
            Err(Error::Stopped(reason))
        );
        let (state,charge,answers,grades):(String,i64,i64,i64)=f.db.db.query_row(
            "SELECT state,charged,(SELECT count(*) FROM trial_outputs),(SELECT count(*) FROM trial_grades) FROM stage_attempts",
            [],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
        assert_eq!(
            (state.as_str(), charge, answers, grades),
            (
                if outputs == 0 { "released" } else { "failed" },
                0,
                outputs,
                0
            )
        );
    }
}

#[test]
fn extension_is_pinned_private_and_independently_playable() {
    let mut f = Fixture::new();
    let pack = f.db.authoring_pack().unwrap();
    assert_eq!(pack.manifest().cases.len(), 13);
    assert_eq!(pack.revision(), crate::author::pool_revision());
    assert!(
        !f.db
            .installed()
            .unwrap()
            .iter()
            .any(|p| p.revision == pack.revision())
    );
    for case in &pack.manifest().cases {
        let answer: String =
            playback_data(pack.revision(), &case.id, ANSWERS, EXTRA_ANSWERS).unwrap();
        let obs: Observations =
            playback_data(pack.revision(), &case.id, OBSERVATIONS, EXTRA_OBSERVATIONS).unwrap();
        assert_eq!(obs.answer, Digest::bytes(answer.as_bytes()), "{}", case.id);
        assert!(assess(&pack, &case.id, &obs).unwrap().simulated);
        for path in &case.private {
            assert_ne!(pack.review_asset(path), Some(answer.as_str()))
        }
        assert!(
            crate::validate::code::check(&pack, &case.id).is_some(),
            "{}",
            case.id
        );
        let starter = case.starter.as_deref().unwrap();
        let name = starter.rsplit('/').next().unwrap();
        let files = [(
            name.to_string(),
            pack.review_asset(starter).unwrap().to_owned(),
        )]
        .into();
        crate::patch::apply(&files, &[name], answer.as_bytes()).unwrap();
    }
    let last = &pack.manifest().cases[12].id;
    assert!(playback_data::<String>(bundled_revision(), last, ANSWERS, EXTRA_ANSWERS).is_err());
    assert_eq!(
        Digest::document(EXTRA_ANSWERS.as_bytes()).to_string(),
        "8acf4a0e20765c45d98994794c4a056aa7e82e0c2c566a4a420d7aaf1d6c8b5b"
    );
    assert_eq!(
        Digest::document(EXTRA_OBSERVATIONS.as_bytes()).to_string(),
        "fea9739e428e55e77a7bbe242cc796c9ea3f7feab879e86ba26909b20e482dc2"
    );
}

#[test]
fn alternate_runner_sees_only_public_context_and_must_match_its_evidence() {
    let mut f = Fixture::new();
    let scope = f.reserve();
    let started = Instant::now();
    let interrupt = AtomicBool::new(false);
    let run = |_: Digest, context: &Context| {
        assert_eq!(context.case, "export-flags");
        let starter = context
            .inputs
            .iter()
            .find(|(file, _)| file.ends_with("export.py"))
            .unwrap()
            .1;
        let first = starter.lines().next().unwrap();
        Some(format!(
            "--- a/export.py\n+++ b/export.py\n@@ -1,1 +1,2 @@\n {first}\n+# Different patch\n"
        ))
    };
    let play = Playback {
        handoff: None,
        produce: &run,
        observations: OBSERVATIONS,
        control: Control {
            interrupt: &interrupt,
            started,
        },
        started,
    };
    let saved = f.db.controlled_play(&f.request, scope, play).unwrap();
    assert!(saved.grade.is_none());
    let captured = f.db.required(scope, saved.answer, Kind::Patch).unwrap();
    assert!(captured.ends_with("+# Different patch\n"));
}
