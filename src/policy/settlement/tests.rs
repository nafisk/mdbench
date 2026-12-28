use super::*;
use crate::{
    draft::{Draft, Setup},
    input::{Root, Skill},
    pack::{CheckKind, Pack},
    plan::Preview,
    policy::{
        Field, Projection, Settings,
        ledger::{Charges, Phase},
    },
};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn id() -> ActivityId {
    ActivityId::new().unwrap()
}
struct Fixture {
    dir: PathBuf,
    db: Store,
    request: Request,
}
impl Fixture {
    fn new(judge: bool) -> Self {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", id()));
        let mut db = Store::open(&dir).unwrap();
        let root = Root::open(&Path::new("packs/cli-maintenance").canonicalize().unwrap()).unwrap();
        let mut pack = Pack::load(&root, None).unwrap();
        let mut settings = Settings {
            budget: 5,
            ..Settings::default()
        };
        settings.execution.max_cost = Some(2);
        settings.execution.retries = 1;
        let mut preview = Preview::default();
        if judge {
            let dest = dir.join("pack");
            for a in &pack.manifest().assets {
                let path = dest.join(&a.path);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, pack.review_asset(&a.path).unwrap()).unwrap();
            }
            let mut manifest = serde_json::to_value(pack.manifest()).unwrap();
            manifest["cases"][0]["checks"][0]["kind"] = "combined".into();
            fs::write(dest.join("pack.json"), manifest.to_string()).unwrap();
            pack = Pack::load(&Root::open(&dest).unwrap(), None).unwrap();
            preview.capabilities.checks.push(CheckKind::Combined);
            let mut stage = settings.execution.clone();
            stage.agent = "recorded-judge-v1".into();
            stage.model = "simulation-judge-v1".into();
            settings.projection = Some(Projection {
                producer: "execution".into(),
                recipient: stage.recipient.clone(),
                model: stage.model.clone(),
                fields: [Field::Patch].into(),
                redaction: "public-v1".into(),
                bytes: 4096,
            });
            settings.judge = Some(stage);
        }
        db.install_pack(&pack).unwrap();
        let setup = Setup {
            count: 1,
            conditions: crate::draft::Conditions::WithoutSkill,
            ..Setup::default()
        };
        let draft = Draft::select(&[&pack], setup, |_, _| true).unwrap();
        let plan = db
            .save_plan(id(), &draft, &pack, &Skill::NoSkill, &preview, settings)
            .unwrap();
        let request = Request {
            plan,
            approval: plan,
            grant: id(),
            run: id(),
            condition: 0,
            case: "export-flags".into(),
            repetition: 1,
            phase: Phase::Execution,
            owner: id(),
            key: id(),
        };
        db.db
            .execute(
                "INSERT INTO stage_grants VALUES(?1,?2,?3,?4,5,1,?5,0,?6)",
                params![
                    request.grant.to_string(),
                    plan.to_string(),
                    i64::from(rustix::process::geteuid().as_raw()),
                    i64::MAX,
                    judge,
                    db.partition().unwrap().to_string()
                ],
            )
            .unwrap();
        Self { dir, db, request }
    }
    fn send(&mut self) -> ActivityId {
        self.request.key = id();
        let job = self.db.reserve(&self.request, None).unwrap().id;
        self.db
            .db
            .execute(
                "UPDATE stage_attempts SET state='sent' WHERE id=?1",
                [job.to_string()],
            )
            .unwrap();
        job
    }
    fn event(&self, job: ActivityId, disposition: Disposition) -> Settlement {
        Settlement {
            job,
            owner: self.request.owner,
            receipt: Digest::text(&job.to_string()),
            charge: 1,
            disposition,
        }
    }
    fn apply(&mut self, event: Settlement) -> Result<(), Error> {
        let tx = self.db.write()?;
        settle(&tx, event)?;
        tx.commit()?;
        Ok(())
    }
    fn advance(&self) {
        self.db
            .db
            .execute(
                "UPDATE attempt_receipts SET retry_at=0 WHERE retry_at IS NOT NULL",
                [],
            )
            .unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.dir).unwrap();
    }
}

#[test]
fn lost_acknowledgment_keeps_the_maximum_and_a_receipt_settles_once() {
    let mut f = Fixture::new(false);
    let job = f.send();
    f.db.uncertain(job, f.request.owner).unwrap();
    f.db.uncertain(job, f.request.owner).unwrap();
    assert_eq!(
        f.db.charges(f.request.plan).unwrap(),
        Charges {
            confirmed: 0,
            active: 0,
            unresolved: 2
        }
    );
    f.request.key = id();
    assert_eq!(f.db.reserve(&f.request, None), Err(Error::Claimed));
    let event = f.event(job, Disposition::Accepted(Digest::text("0/10")));
    assert_eq!(
        f.apply(Settlement { charge: 3, ..event }),
        Err(Error::Receipt)
    );
    f.apply(event).unwrap();
    f.apply(event).unwrap();
    assert_eq!(
        f.apply(Settlement { charge: 2, ..event }),
        Err(Error::Receipt)
    );
    assert_eq!(
        f.db.charges(f.request.plan).unwrap(),
        Charges {
            confirmed: 1,
            active: 0,
            unresolved: 0
        }
    );
    assert_eq!(f.db.reserve(&f.request, None), Err(Error::Claimed));
}

#[test]
fn malformed_output_is_terminal_and_retry_proof_is_bounded() {
    let mut f = Fixture::new(false);
    let job = f.send();
    f.apply(f.event(job, Disposition::Malformed)).unwrap();
    f.request.key = id();
    assert_eq!(f.db.reserve(&f.request, None), Err(Error::Claimed));
    let mut f = Fixture::new(false);
    let first = f.send();
    let event = f.event(first, Disposition::Transient);
    f.apply(event).unwrap();
    f.request.key = id();
    f.db.db
        .execute("UPDATE attempt_receipts SET retry_at=?1", [i64::MAX])
        .unwrap();
    assert!(matches!(
        f.db.reserve(&f.request, None),
        Err(Error::Backoff(_))
    ));
    f.advance();
    let second = f.send();
    assert_ne!(first, second);
    assert_eq!(
        f.apply(Settlement {
            job: second,
            ..event
        }),
        Err(Error::Receipt)
    );
    f.apply(f.event(second, Disposition::Transient)).unwrap();
    f.request.key = id();
    assert_eq!(f.db.reserve(&f.request, None), Err(Error::Exhausted));
}

#[test]
fn judge_retries_bind_the_same_saved_answer() {
    let mut f = Fixture::new(true);
    let (source, trial, answer) = saved_answer(&mut f, "stored answer");
    let first = f.send();
    f.apply(f.event(first, Disposition::Transient)).unwrap();
    f.advance();
    let changed =
        f.db.retain(&crate::evidence::Artifact::patch(
            Scope { job: source, trial },
            Some("different valid answer"),
            8192,
        ))
        .unwrap();
    let replace = |db: &Store, digest: Digest| {
        assert_eq!(
            db.db
                .execute(
                    "UPDATE trial_outputs SET answer=?1 WHERE job=?2",
                    params![digest.to_string(), source.to_string()]
                )
                .unwrap(),
            1
        );
    };
    replace(&f.db, changed);
    f.request.key = id();
    assert_eq!(f.db.reserve(&f.request, None), Err(Error::MissingAnswer));
    replace(&f.db, answer);
    let second = f.send();
    f.apply(f.event(second, Disposition::Accepted(Digest::text("grade"))))
        .unwrap();
    assert_eq!(
        f.db.db
            .query_row(
                "SELECT count(*) FROM judge_inputs WHERE answer=?1 AND source_job=?2",
                params![answer.to_string(), source.to_string()],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        2
    );
    assert_eq!(f.db.charges(f.request.plan).unwrap().confirmed, 3);
}

fn saved_answer(f: &mut Fixture, body: &str) -> (ActivityId, ActivityId, Digest) {
    let source = f.send();
    let trial = id();
    let artifact = crate::evidence::Artifact::patch(Scope { job: source, trial }, Some(body), 8192);
    let answer = f.db.retain(&artifact).unwrap();
    f.db.db
        .execute(
            "INSERT INTO trial_bindings VALUES(?1,?2,?3,1)",
            params![trial.to_string(), f.request.run.to_string(), f.request.case],
        )
        .unwrap();
    f.db.db
        .execute(
            "INSERT INTO trial_outputs VALUES(?1,?2,'input',?3,1)",
            params![source.to_string(), trial.to_string(), answer.to_string()],
        )
        .unwrap();
    f.apply(f.event(source, Disposition::Accepted(answer)))
        .unwrap();
    f.request.phase = Phase::Judging;
    (source, trial, answer)
}

#[test]
fn judge_receives_only_the_bound_patch_after_its_digest_commits() {
    let mut f = Fixture::new(true);
    let (source, trial, answer) = saved_answer(&mut f, "stored answer");
    let policy =
        f.db.review(f.request.plan)
            .unwrap()
            .settings
            .projection
            .unwrap();
    f.request.key = id();
    let job = f.db.reserve(&f.request, None).unwrap().id;
    let packet = f.db.judge_packet(&f.request, job, &policy).unwrap();
    let observed = Store::open(&f.dir).unwrap();
    let (digest,n,state):(String,i64,String)=observed.db.query_row(
        "SELECT p.digest,p.bytes,a.state FROM judge_projections p JOIN stage_attempts a ON a.id=p.job WHERE p.job=?1",
        [job.to_string()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    let payload = packet.payload();
    assert_eq!(payload, r#"{"patch":"stored answer"}"#);
    assert_eq!(packet.source, Scope { job: source, trial });
    assert_eq!(packet.answer, answer);
    assert_eq!(digest, Digest::document(payload.as_bytes()).to_string());
    assert_eq!(packet.digest.to_string(), digest);
    assert_eq!((n, state.as_str()), (payload.len() as i64, "sent"));
    assert!(f.db.judge_packet(&f.request, job, &policy).is_err());
}

#[test]
fn denied_projections_preserve_the_saved_answer_and_send_nothing() {
    let mut f = Fixture::new(true);
    let (source, trial, answer) = saved_answer(&mut f, "stored answer");
    let expected =
        f.db.review(f.request.plan)
            .unwrap()
            .settings
            .projection
            .unwrap();
    for change in 0..7 {
        let mut policy = expected.clone();
        match change {
            0 => policy.recipient = "elsewhere".into(),
            1 => policy.model = "other".into(),
            2 => policy.producer = "author".into(),
            3 => policy.redaction = "raw".into(),
            4 => {
                policy.fields.insert(Field::PublicChecks);
            }
            5 => policy.bytes += 1,
            _ => {}
        }
        f.request.key = id();
        let job = f.db.reserve(&f.request, None).unwrap().id;
        if change == 6 {
            f.db.db
                .execute("UPDATE stage_grants SET revoked=1", [])
                .unwrap();
        }
        assert!(f.db.judge_packet(&f.request, job, &policy).is_err());
        assert_eq!(
            f.db.required(Scope { job: source, trial }, answer, Kind::Patch)
                .unwrap(),
            "stored answer"
        );
    }
    for table in [
        "judge_projections",
        "stage_attempts WHERE stage='judging' AND state!='released'",
    ] {
        assert_eq!(
            f.db.db
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn judge_byte_limit_counts_encoded_json_and_never_falls_back_to_an_excerpt() {
    let mut f = Fixture::new(true);
    let body = "a\n".repeat(1500);
    let (source, trial, answer) = saved_answer(&mut f, &body);
    let dest =
        f.db.review(f.request.plan)
            .unwrap()
            .settings
            .projection
            .unwrap();
    f.request.key = id();
    let job = f.db.reserve(&f.request, None).unwrap().id;
    assert!(matches!(
        f.db.judge_packet(&f.request, job, &dest),
        Err(crate::evidence::Error::Incomplete(
            crate::evidence::State::Truncated
        ))
    ));
    assert_eq!(
        f.db.required(Scope { job: source, trial }, answer, Kind::Patch)
            .unwrap(),
        body
    );
    assert_eq!(
        f.db.db
            .query_row("SELECT count(*) FROM judge_projections", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}
