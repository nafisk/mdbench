use super::*;
use crate::{input::Root, runtime};
use std::path::{Path, PathBuf};

struct Home(PathBuf);
impl Drop for Home {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}
fn fixture(count: usize) -> (Home, Store, Pack, AuthorPlan) {
    let home = Home(
        std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(ActivityId::new().unwrap().to_string()),
    );
    let mut db = Store::open(&home.0).unwrap();
    let root = Root::open(&Path::new("packs/cli-maintenance").canonicalize().unwrap()).unwrap();
    let pack = Pack::load(&root, Some(runtime::bundled_revision())).unwrap();
    db.install_pack(&pack).unwrap();
    let skill = Snapshot::paste("unshared candidate skill".as_bytes()).unwrap();
    let id = db.plan_author(&pack, &skill, count).unwrap();
    let p = db.author_plan(id).unwrap().unwrap();
    assert!(p.provenance.informed_by.is_none());
    assert_eq!(db.author_skill(&p).unwrap().markdown(), skill.markdown());
    (home, db, pack, p)
}

fn grant(db: &mut Store, plan: &AuthorPlan, key: &'static str) -> Launch<'static> {
    let mut policy = db.author_policy(plan).unwrap();
    policy.expires = ledger::now().unwrap() + 1000;
    let id = policy.plan;
    let grant = db.apply_grant(policy).unwrap();
    Launch {
        plan: id,
        approval: id,
        grant,
        key,
    }
}

#[test]
fn six_saved_four_checked_then_only_missing_slots_are_generated() {
    let (home, mut db, pack, plan) = fixture(10);
    let id = plan.draft;
    let launch = grant(&mut db, &plan, "create");
    let b = db.reserve_draft(&launch).unwrap().unwrap();
    db.handoff_draft(&b).unwrap();
    let mut seen = BTreeSet::new();
    for task in &plan.tasks[..6] {
        let item = recorded::case(&pack, &task.case, &mut seen).unwrap();
        db.publish_item(&b, task, &item).unwrap();
    }
    assert_eq!(
        db.finish_batch(&b, "cancelled").unwrap().status,
        "cancelled"
    );
    drop(b);
    // Seed existing evidence to exercise recovery independently of the validator.
    db.db
        .execute(
            "UPDATE author_slots SET validation=?1 WHERE position<=4",
            [Digest::text("control fixture").to_string()],
        )
        .unwrap();
    drop(db);
    let mut db = Store::open(&home.0).unwrap();
    let d = db.author_draft(id).unwrap();
    assert_eq!(d.slots.iter().filter(|s| s.item.is_some()).count(), 6);
    assert_eq!(
        d.slots
            .iter()
            .filter(|s| s.item.is_some() && s.validation.is_none())
            .count(),
        2
    );
    assert!(
        !serde_json::to_string(&d)
            .unwrap()
            .contains("private/reference")
    );
    let next = db.plan_author_change(id, Operation::Create, 0).unwrap();
    let plan = db.author_plan(next).unwrap().unwrap();
    assert_eq!(
        plan.tasks.iter().map(|t| t.position).collect::<Vec<_>>(),
        [7, 8, 9, 10]
    );
    let next = grant(&mut db, &plan, "continue");
    let flag = AtomicBool::new(false);
    assert_eq!(db.run_author(&next, &flag).unwrap().status, "complete");
    assert_eq!(db.run_author(&next, &flag).unwrap().status, "complete");
    let done = db.author_draft(id).unwrap();
    assert!(
        done.slots
            .iter()
            .all(|s| s.item.is_some() && s.task.version == 1)
    );
    assert_eq!(
        done.slots.iter().filter(|s| s.validation.is_some()).count(),
        4
    );
    assert!(db.history().unwrap().is_empty());
    assert_eq!(
        db.db
            .query_row("SELECT count(*) FROM author_publications", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        10
    );
}

#[test]
fn unresolved_delivery_holds_all_claims_until_the_local_owner_is_gone() {
    let (_home, mut db, _pack, plan) = fixture(3);
    let launch = grant(&mut db, &plan, "uncertain");
    let b = db.reserve_draft(&launch).unwrap().unwrap();
    db.handoff_draft(&b).unwrap();
    db.stop("uncertain").unwrap();
    let request = b.request;
    assert!(db.reconcile_author(request).is_err());
    drop(b);
    assert!(
        db.author_draft(plan.draft)
            .unwrap()
            .slots
            .iter()
            .all(|s| s.claim == Some(request))
    );
    assert!(
        db.plan_author_change(plan.draft, Operation::Create, 0)
            .is_err()
    );
    db.reconcile_author(request).unwrap();
    assert!(
        db.author_draft(plan.draft)
            .unwrap()
            .slots
            .iter()
            .all(|s| s.claim.is_none())
    );
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn late_authoring_cannot_replace_edits_or_approve_its_own_suggestion() {
    let (_home, mut db, pack, plan) = fixture(1);
    let launch = grant(&mut db, &plan, "edit");
    let b = db.reserve_draft(&launch).unwrap().unwrap();
    db.handoff_draft(&b).unwrap();
    let task = &plan.tasks[0];
    let item = recorded::case(&pack, &task.case, &mut BTreeSet::new()).unwrap();
    let mut edited = item.clone();
    edited.checks.clear();
    let d = db.author_draft(plan.draft).unwrap();
    db.edit_author_slot(plan.draft, d.revision, 1, &edited)
        .unwrap();
    assert!(db.publish_item(&b, task, &item).is_err());
    db.finish_batch(&b, "partial").unwrap();
    drop(b);
    let p = db
        .plan_author_change(plan.draft, Operation::ProposeChecks, 1)
        .unwrap();
    let proposal = db.author_plan(p).unwrap().unwrap();
    let mut next = grant(&mut db, &proposal, "suggest");
    let authorized = next.grant;
    next.grant = launch.grant;
    assert!(db.run_author(&next, &AtomicBool::new(false)).is_err());
    next.grant = authorized;
    db.run_author(&next, &AtomicBool::new(false)).unwrap();
    let slot = &db.author_draft(plan.draft).unwrap().slots[0];
    assert_eq!(slot.item.as_ref(), Some(&edited));
    assert!(slot.validation.is_none());
    assert_eq!(slot.proposal.as_ref().unwrap().checks, item.checks);
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn revocation_and_stale_approval_prevent_delivery() {
    let (_home, mut db, _pack, plan) = fixture(1);
    let mut l = grant(&mut db, &plan, "cancel");
    l.approval = Digest::text("wrong");
    assert!(db.reserve_draft(&l).is_err());
    l.approval = l.plan;
    let b = db.reserve_draft(&l).unwrap().unwrap();
    db.revoke_grant(l.grant).unwrap();
    assert!(db.handoff_draft(&b).is_err());
    let slot = &db.author_draft(plan.draft).unwrap().slots[0];
    assert!(slot.claim.is_none() && slot.item.is_none());
}

#[test]
fn quarantine_interrupts_draft_owner_and_does_not_change_saved_slots() {
    let (_home, mut db, pack, plan) = fixture(2);
    let launch = grant(&mut db, &plan, "quarantine");
    let batch = db.reserve_draft(&launch).unwrap().unwrap();
    db.handoff_draft(&batch).unwrap();
    let first = &plan.tasks[0];
    let item = recorded::case(&pack, &first.case, &mut BTreeSet::new()).unwrap();
    db.publish_item(&batch, first, &item).unwrap();
    db.notify_case(
        plan.tasks[1].origin,
        crate::pack::registry::Action::Quarantine,
        "Control disclosed",
    )
    .unwrap();
    assert_ne!(db.lookup(launch.key).unwrap().status, "active");
    assert!(db.publish_item(&batch, &plan.tasks[1], &item).is_err());
    assert_eq!(
        db.author_draft(plan.draft).unwrap().slots[0].item.as_ref(),
        Some(&item)
    );
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn validation_has_its_own_scope_budget_inputs_and_control_keys() {
    let (_home, mut db, pack, plan) = fixture(1);
    let launch = grant(&mut db, &plan, "create");
    let stop = AtomicBool::new(false);
    db.run_author(&launch, &stop).unwrap();
    let id = db.plan_validation(plan.draft).unwrap();
    let check = db.author_plan(id).unwrap().unwrap();
    let preview = check.validation.as_ref().unwrap();
    assert_eq!(
        (
            preview.controls,
            preview.executions,
            preview.model_calls,
            preview.ceiling
        ),
        (5, 0, 0, 0)
    );
    assert_eq!(preview.recipients, ["local"]);
    let inputs = crate::validate::controls(&pack, &check.tasks[0], true).unwrap();
    for input in inputs {
        let text = store::encode(&input).unwrap();
        assert!(
            text.len() < 512
                && !text.contains("unshared candidate")
                && !text.contains("session")
                && !text.contains(&plan.skill.to_string())
        );
    }
    let mut wrong = db.author_policy(&check).unwrap();
    wrong.expires = ledger::now().unwrap() + 100;
    wrong.stages = vec!["execution".into()];
    assert!(db.apply_grant(wrong).is_err());
    let mut request = grant(&mut db, &check, "validate");
    let own = request.grant;
    request.grant = launch.grant;
    assert!(db.run_author(&request, &stop).is_err());
    request.grant = own;
    db.db
        .execute(
            "UPDATE stage_grants SET execution=1 WHERE id=?1",
            [own.to_string()],
        )
        .unwrap();
    assert!(db.run_author(&request, &stop).is_err());
    db.db
        .execute(
            "UPDATE stage_grants SET execution=0 WHERE id=?1",
            [own.to_string()],
        )
        .unwrap();
    for _ in 0..2 {
        assert_eq!(db.run_author(&request, &stop).unwrap().status, "complete")
    }
    let counts: (i64, i64, i64) = db
        .db
        .query_row(
            "SELECT count(*),count(DISTINCT control),sum(expected=observed) FROM draft_controls",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(counts, (5, 5, 5));
    assert!(
        db.author_draft(plan.draft).unwrap().slots[0]
            .validation
            .is_some()
    );
    assert!(db.plan_validation(plan.draft).is_err());
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn missing_evidence_stays_in_draft_and_repeated_checks_reuse_the_same_claims() {
    let (_home, mut db, _, p) = fixture(2);
    let stop = AtomicBool::new(false);
    let create = grant(&mut db, &p, "create");
    db.run_author(&create, &stop).unwrap();
    let d = db.author_draft(p.draft).unwrap();
    let mut changed = d.slots[1].item.clone().unwrap();
    changed.assignment.push_str(" Keep archived plans.");
    db.edit_author_slot(d.id, d.revision, 2, &changed).unwrap();
    for key in ["first", "again"] {
        let id = db.plan_validation(p.draft).unwrap();
        let check = db.author_plan(id).unwrap().unwrap();
        let launch = grant(&mut db, &check, key);
        assert_eq!(db.run_author(&launch, &stop).unwrap().status, "partial");
        let saved = db.author_draft(p.draft).unwrap();
        assert!(saved.slots[0].validation.is_some() && saved.slots[1].validation.is_none());
    }
    assert_eq!(
        db.db
            .query_row(
                "SELECT count(*) FROM draft_controls WHERE position=2 AND observed='unverified'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        5
    );
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn validation_receipt_binds_private_patch_evidence_and_public_case() {
    let (_home, mut db, _, plan) = fixture(1);
    let launch = grant(&mut db, &plan, "draft");
    let stop = AtomicBool::new(false);
    db.run_author(&launch, &stop).unwrap();
    let id = db.plan_validation(plan.draft).unwrap();
    let p = db.author_plan(id).unwrap().unwrap();
    let launch = grant(&mut db, &p, "check");
    assert_eq!(db.run_author(&launch, &stop).unwrap().status, "complete");
    let digest = db.author_draft(p.draft).unwrap().slots[0]
        .validation
        .unwrap();
    let doc: String = db
        .db
        .query_row(
            "SELECT document FROM validation_evidence WHERE digest=?1",
            [digest.to_string()],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(Digest::document(doc.as_bytes()), digest);
    assert!(doc.contains(&p.tasks[0].origin.to_string()));
    assert!(
        doc.contains("starter")
            && doc.contains("patch")
            && doc.contains("result")
            && !doc.contains("unshared candidate")
    );
}

#[test]
fn proposals_need_explicit_review_then_separate_validation() {
    let (_home, mut db, _, p) = fixture(1);
    let stop = AtomicBool::new(false);
    let launch = grant(&mut db, &p, "create");
    db.run_author(&launch, &stop).unwrap();
    let d = db.author_draft(p.draft).unwrap();
    let mut item = d.slots[0].item.clone().unwrap();
    item.checks.clear();
    db.edit_author_slot(d.id, d.revision, 1, &item).unwrap();
    assert!(db.plan_validation(d.id).is_err());
    for (key, accept) in [("decline", false), ("approve", true)] {
        let id = db
            .plan_author_change(d.id, Operation::ProposeChecks, 1)
            .unwrap();
        let plan = db.author_plan(id).unwrap().unwrap();
        let request = grant(&mut db, &plan, key);
        db.run_author(&request, &stop).unwrap();
        let draft = db.author_draft(d.id).unwrap();
        assert!(db.review_proposal(d.id, d.revision, 1, true).is_err());
        db.review_proposal(d.id, draft.revision, 1, accept).unwrap();
        let saved = db.author_draft(d.id).unwrap();
        assert!(saved.slots[0].validation.is_none() && saved.slots[0].proposal.is_none());
        assert_eq!(
            saved.slots[0].item.as_ref().unwrap().checks.is_empty(),
            !accept
        );
        assert_eq!(db.plan_validation(d.id).is_ok(), accept);
    }
    assert!(db.history().unwrap().is_empty());
}

#[test]
fn recovery_preview_never_stops_a_live_owner_and_fresh_key_replays_once() {
    let (_home, mut db, _, plan) = fixture(2);
    let job = grant(&mut db, &plan, "lost");
    let batch = db.reserve_draft(&job).unwrap().unwrap();
    db.handoff_draft(&batch).unwrap();
    let token = db.plan_author_recovery(plan.draft).unwrap();
    assert_eq!(db.recovery_target(token).unwrap(), Some(batch.request));
    assert!(db.run_author_recovery(token, "resolve").is_err());
    assert_eq!(db.lookup(job.key).unwrap().status, "active");
    drop(batch);
    for _ in 0..2 {
        let completed = db.run_author_recovery(token, "resolve").unwrap();
        assert!(completed.runs.is_empty());
        assert_eq!(completed.status, "complete");
    }
    assert_eq!(db.lookup(job.key).unwrap().status, "partial");
    assert!(db.pending_author_request(plan.draft).unwrap().is_none());
    assert!(db.run_author_recovery(token, "different").is_err());
    assert!(db.history().unwrap().is_empty());
    let next = db
        .plan_author_change(plan.draft, Operation::Create, 0)
        .unwrap();
    assert_eq!(db.author_plan(next).unwrap().unwrap().tasks.len(), 2);
}
