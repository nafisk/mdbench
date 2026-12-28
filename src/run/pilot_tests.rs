use super::*;
use crate::{
    calibration::{self, Pilot, Target},
    draft::{Conditions, Setup},
    input::{Skill, Snapshot},
    plan::Preview,
    policy::{
        Settings,
        settlement::{self, Disposition, Settlement},
    },
    runtime::tests::Fixture,
};
use std::collections::BTreeSet;

#[test]
fn pilot_grant_is_distinct_and_one_retry_is_not_a_sample() {
    let mut f = Fixture::with_setup(Setup {
        conditions: Conditions::Compare,
        ..Default::default()
    });
    let original = f.db.review(f.request.plan).unwrap();
    let mut draft = f.db.draft(original.draft, None).unwrap();
    draft.workload(Conditions::Compare, calibration::REPETITIONS, None);
    let pack =
        f.db.pinned_pack(original.candidate.source().revision, None)
            .unwrap();
    let skill = Skill::Reviewed(Snapshot::paste(&b"unique reviewed instruction"[..]).unwrap());
    let mut settings = Settings::default();
    settings.execution.retries = 1;
    let draft_id = activity().unwrap();
    let plan = |db: &mut Store, target| {
        db.save_plan(
            draft_id,
            &draft,
            &pack,
            &skill,
            &Preview {
                pilot: Some(Pilot::recorded(target)),
                ..Preview::default()
            },
            settings.clone(),
        )
    };
    assert!(plan(&mut f.db, Target::BinarySuccess).is_err());
    let plan = plan(&mut f.db, Target::ScoreAtLeastEight).unwrap();
    let review = f.db.review(plan).unwrap();
    assert_eq!(review.candidate.slots(), 100);
    assert_eq!(review.estimate.execution_attempts, 200);
    assert_eq!(review.candidate.suite(), original.candidate.suite());
    let mut policy = f.db.grant_policy(plan, &review).unwrap();
    policy.expires = i64::MAX;
    policy.stages.remove(0);
    assert!(f.db.apply_grant(policy).is_err());
    let mut launch = Launch {
        plan,
        approval: plan,
        grant: f.request.grant,
        key: "pilot-100",
    };
    assert!(f.db.launch(&launch).is_err());
    assert!(f.db.history().unwrap().is_empty());
    let mut policy = f.db.grant_policy(plan, &review).unwrap();
    policy.expires = i64::MAX;
    launch.grant = f.db.apply_grant(policy).unwrap();
    let key = request_id(launch.key).unwrap();
    let (_lock, work) = f.db.freeze(&launch, key).unwrap().unwrap();
    // Inject a trusted, zero-cost transient receipt after a real reservation.
    let first = &work[0].request;
    let job = f.db.reserve(first, None).unwrap().id;
    let tx = f.db.immediate().unwrap();
    tx.execute(
        "UPDATE stage_attempts SET state='sent' WHERE id=?1",
        [job.to_string()],
    )
    .unwrap();
    settlement::settle(
        &tx,
        Settlement {
            job,
            owner: first.owner,
            receipt: Digest::text("transient"),
            charge: 0,
            disposition: Disposition::Transient,
        },
    )
    .unwrap();
    store::commit_authority(tx).unwrap();
    let receipt =
        f.db.finish_work(
            key,
            &work,
            Control {
                interrupt: &AtomicBool::new(false),
                started: Instant::now(),
            },
        )
        .unwrap();
    assert_eq!(receipt.status, "complete", "{:?}", receipt.reason);
    let schedule = f.db.comparison_schedule(receipt.runs[0]).unwrap().unwrap();
    assert_eq!(schedule.algorithm, calibration::ORDER);
    assert_eq!(schedule.planned.len(), 100);
    assert_eq!(schedule.dispatched.len(), 101);
    assert_eq!(
        schedule
            .dispatched
            .iter()
            .filter(|id| **id == work[0].trial)
            .count(),
        2
    );
    let seeds = schedule
        .planned
        .iter()
        .filter_map(|slot| slot.requested_seed)
        .collect::<BTreeSet<_>>();
    assert_eq!(seeds.len(), 100);
    let mut pairs: Vec<_> = (0..50).collect();
    let seed = Digest::list(&[schedule.seed, Digest::text("pairs")]);
    pairs.sort_by_key(|&i| Digest::list(&[seed, Digest::integer(i as i128)]));
    let mut leads = [0, 1];
    leads.sort_by_key(|&i| Digest::list(&[schedule.seed, Digest::integer(i as i128)]));
    for (pos, index) in pairs.into_iter().enumerate() {
        for offset in 0..2 {
            let slot = &schedule.planned[2 * pos + offset];
            assert_eq!(slot.case, review.candidate.members()[index % 10].id);
            assert_eq!(slot.repetition, index / 10 + 1);
            assert_eq!(slot.run, receipt.runs[leads[(pos + offset) % 2]]);
        }
    }
    for run in receipt.runs {
        let v = f.db.inspect(run, None).unwrap();
        assert_eq!(v.trials.observed(), 50);
        assert!(v.cases.iter().all(|c| c.trials.len() == 5));
    }
    assert_eq!(f.db.launch(&launch).unwrap().request, key);
    launch.key = "pilot-again";
    assert!(f.db.launch(&launch).is_err());
}

#[test]
fn judged_pilot_withholds_conditions_and_uses_separate_answers() {
    use crate::draft::Draft;
    let mut f = Fixture::new();
    let pack =
        f.db.pinned_pack(crate::runtime::bundled_revision(), None)
            .unwrap()
            .judged_sample()
            .unwrap();
    f.db.install_pack(&pack).unwrap();
    let setup = Setup {
        count: 1,
        trials: calibration::REPETITIONS,
        conditions: Conditions::Compare,
        ..Default::default()
    };
    let draft = Draft::select(&[&pack], setup, |_, _| true).unwrap();
    let skill = Skill::Reviewed(Snapshot::paste(&b"private pilot instruction"[..]).unwrap());
    let options = Preview {
        pilot: Some(Pilot::recorded(Target::ScoreAtLeastEight)),
        capabilities: crate::cli::capabilities(&pack),
        ..Preview::default()
    };
    let plan =
        f.db.save_plan(
            activity().unwrap(),
            &draft,
            &pack,
            &skill,
            &options,
            crate::judge::defaults(),
        )
        .unwrap();
    let review = f.db.review(plan).unwrap();
    let mut value = serde_json::json!(review);
    value["pilot"].as_object_mut().unwrap().remove("target");
    assert!(serde_json::from_value::<crate::plan::review::Review>(value).is_err());
    let mut policy = f.db.grant_policy(plan, &review).unwrap();
    policy.expires = i64::MAX;
    let grant = f.db.apply_grant(policy).unwrap();
    let receipt =
        f.db.launch(&Launch {
            plan,
            approval: plan,
            grant,
            key: "pilot-judges",
        })
        .unwrap();
    assert_eq!(receipt.status, "complete", "{:?}", receipt.reason);
    // Ten separate answer bindings, identical recipient bytes for identical fixture answers.
    // Including condition, trial or seed in the payload would change its digest.
    let counts:(i64,i64,i64)=f.db.db.query_row("SELECT count(*),count(DISTINCT digest),(SELECT count(DISTINCT trial) FROM trial_outputs) FROM judge_projections",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
    assert_eq!(counts, (10, 1, 10));
}
