use mdbench::{
    draft::{Conditions, Custom, Draft, Setup},
    identity::Digest,
    input::{Root, Skill, Snapshot},
    metrics::Policy,
    pack::{CheckKind, Deliverable, Pack},
    plan::{Block, Condition, Preview, prepare},
};
use std::{num::NonZeroUsize, path::Path};

fn pack() -> Pack {
    let root = Root::open(&Path::new("packs/cli-maintenance").canonicalize().unwrap()).unwrap();
    Pack::load(&root, None).unwrap()
}

fn draft(pack: &Pack, conditions: Conditions) -> Draft {
    Draft::select(
        &[pack],
        Setup {
            conditions,
            ..Setup::default()
        },
        |_, _| true,
    )
    .unwrap()
}

fn skill(text: &str) -> Skill {
    Skill::Reviewed(Snapshot::paste(text.as_bytes()).unwrap())
}

#[test]
fn conditions_share_a_single_frozen_candidate_without_consuming_the_draft() {
    let p = pack();
    let mut d = draft(&p, Conditions::Compare);
    let original = d.clone();
    let preview = Preview::default();
    let a = prepare(&d, &p, &skill("version 1"), &preview).unwrap();
    let b = prepare(&d, &p, &skill("version 2"), &preview).unwrap();
    assert_eq!(a.suite(), b.suite());
    assert_eq!(a.members().len(), 10);
    assert_eq!(a.conditions()[1], Condition::WithoutSkill);
    assert_ne!(a.conditions()[0], b.conditions()[0]);
    assert_eq!(a.slots(), 20);
    assert_eq!(a.repetitions(), 1);
    assert!(a.simulated());
    assert_eq!(original, d);
    let none = prepare(
        &draft(&p, Conditions::WithoutSkill),
        &p,
        &Skill::NoSkill,
        &preview,
    )
    .unwrap();
    assert_eq!(none.suite(), a.suite());
    assert_eq!(none.slots(), 10);
    d.remove("empty-input").unwrap();
    assert_eq!(a.members().len(), 10);
    assert_ne!(a.draft_revision(), d.revision());
    assert_ne!(
        a.suite(),
        prepare(&d, &p, &skill("version 1"), &preview)
            .unwrap()
            .suite()
    );
}

#[test]
fn capabilities_are_checked_before_accepting_a_case() {
    let p = pack();
    let d = draft(&p, Conditions::Skill);
    let s = skill("version 1");
    let mut opts = Preview::default();
    assert_eq!(
        prepare(&d, &p, &Skill::NoSkill, &opts),
        Err(Block::MissingSkill)
    );
    opts.capabilities.instructions = false;
    assert_eq!(
        prepare(&d, &p, &s, &opts),
        Err(Block::UnsupportedInstructions)
    );
    opts.capabilities.instructions = true;
    opts.capabilities.deliverables = vec![Deliverable::Text];
    assert_eq!(
        prepare(&d, &p, &s, &opts),
        Err(Block::Deliverable(Deliverable::Patch))
    );
    opts.capabilities.deliverables.push(Deliverable::Patch);
    opts.capabilities.checks.clear();
    assert_eq!(
        prepare(&d, &p, &s, &opts),
        Err(Block::Check(CheckKind::Fixture))
    );
}

#[test]
fn validation_is_bound_to_content_and_metric() {
    let p = pack();
    let mut d = draft(&p, Conditions::WithoutSkill);
    let mut opts = Preview::default();
    let mut custom = Custom {
        assignment: "Repair export".into(),
        setup: "Two output names".into(),
        expected: None,
        checks: vec![],
        improvements: vec![],
    };
    let id = "export-flags";
    d.edit(id, custom.clone()).unwrap();
    let preview = |d: &Draft, opts: &Preview| prepare(d, &p, &Skill::NoSkill, opts);
    assert_eq!(preview(&d, &opts), Err(Block::MissingChecks(id.into())));
    custom.checks = vec!["left".into(), "right".into()];
    d.edit(id, custom.clone()).unwrap();
    assert_eq!(preview(&d, &opts), Err(Block::SeparateSuite(id.into())));
    custom.checks.extend(["empty".into(), "both".into()]);
    custom.improvements = vec!["explain".into(), "example".into()];
    d.edit(id, custom.clone()).unwrap();
    let Err(Block::MissingValidation { subject, .. }) = preview(&d, &opts) else {
        panic!("missing proof")
    };
    opts.validations
        .insert(subject, Digest::text("synthetic validation"));
    assert_eq!(preview(&d, &opts).unwrap().members()[0].revision, subject);
    custom.checks[0] = "new".into();
    d.edit(id, custom).unwrap();
    assert!(
        matches!(preview(&d,&opts),Err(Block::MissingValidation{subject:new,..}) if new!=subject)
    );
    opts.policy = Policy::Binary;
    assert!(matches!(
        preview(&d, &opts),
        Err(Block::MissingValidation { .. })
    ));
    assert!(matches!(
        preview(&draft(&p, Conditions::WithoutSkill), &opts),
        Err(Block::SeparateSuite(_))
    ));
}

#[test]
fn provenance_changes_selection_and_trial_counts_are_checked() {
    let p = pack();
    let d = draft(&p, Conditions::WithoutSkill);
    let mut options = Preview::default();
    let suite = |o: &Preview| prepare(&d, &p, &Skill::NoSkill, o).unwrap().suite();
    let original = suite(&options);
    options.authoring = Some(Digest::text("instruction-aware generation"));
    let informed = suite(&options);
    assert_ne!(original, informed);
    options.calibration = Some(Digest::text("pilot"));
    assert_ne!(informed, suite(&options));
    let oversized = Draft::select(
        &[&p],
        Setup {
            trials: NonZeroUsize::MAX,
            conditions: Conditions::WithoutSkill,
            ..Setup::default()
        },
        |_, _| true,
    )
    .unwrap();
    assert_eq!(
        prepare(&oversized, &p, &Skill::NoSkill, &options),
        Err(Block::TooManyTrials)
    );
}
