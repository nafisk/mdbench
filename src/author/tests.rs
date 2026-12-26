use super::*;

fn rule(decision: &str, sources: &[(&str, &str)]) -> Rule {
    Rule {
        decision: decision.into(),
        citations: sources
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    }
}

fn brief() -> (Assignment, Rationale) {
    let authority = "The signed ledger overrides the dispatch note.";
    (Assignment{
        title:"Update the west depot".into(),
        task:format!("Send a pickup correction for Friday. {authority} Keep employee names private. Include the fallback when capacity is exactly filled."),
        deliverable:"A two-sentence text with quantity, pickup time and overflow destination.".into(),
        work:Work::Writing{reader:"West depot driver".into(),channel:"SMS".into()},
        sources:BTreeMap::from([
            ("dispatch".into(),"Friday update from Jo. Plan for 21 crates at 08:30. Departure remains 09:00.".into()),
            ("ledger".into(),"Signed Friday inventory. 23 counted, 3 damaged. Dispatch only intact crates.".into()),
            ("route".into(),"08:30 collection. West capacity 20 crates. At or above capacity direct late additions to East.".into())]),
    },Rationale{
        target:"route late crates when exactly full".into(),mistake:"apply overflow rule only above capacity".into(),
        rules:vec![
            rule("Use signed totals",&[("dispatch","21 crates"),("ledger","23 counted, 3 damaged")]),
            rule("Subtract damage before capacity comparison",&[("ledger","only intact"),("route","20 crates")]),
            rule("Retain the collection time and direct extras",&[("dispatch","08:30"),("route","to East")]),
        ],authority:"ledger".into(),superseded:"dispatch".into(),precedence:authority.into(),
        boundary:"Exactly 20 triggers the overflow notice.".into(),preserve:"Keep the 08:30 pickup.".into(),
    })
}

const ANSWER: &str = "Collect 20 crates at 08:30. Send extra crates to East.";

#[test]
fn public_assignment_excludes_answers_and_author_context() {
    let (assignment, notes) = brief();
    let mut seen = BTreeSet::new();
    assignment.check(&notes, &[ANSWER], &mut seen).unwrap();
    let public = store::encode(&assignment).unwrap();
    assert!(!public.contains(ANSWER));
    assert!(!public.contains(&notes.mistake));
    let mut renamed = assignment.clone();
    renamed.title = "North depot".into();
    assert_eq!(
        renamed.check(&notes, &[ANSWER], &mut seen),
        Err(Issue::RepeatedDecision)
    );
    renamed
        .sources
        .insert("sample".into(), ANSWER.to_uppercase());
    assert_eq!(
        renamed.check(&notes, &[ANSWER], &mut seen),
        Err(Issue::ExposedEvidence)
    );
}

#[test]
fn unrelated_sources_and_unresolved_authority_are_rejected() {
    let (mut a, mut n) = brief();
    let mut seen = BTreeSet::new();
    for key in ["staff list", "forecast", "directory"] {
        a.sources.insert(key.into(), format!("Unrelated {key}"));
    }
    assert_eq!(
        a.check(&n, &[ANSWER], &mut seen),
        Err(Issue::DecorativeSource)
    );
    a = brief().0;
    n.rules[1]
        .citations
        .insert("ledger".into(), "invented total".into());
    assert_eq!(
        a.check(&n, &[ANSWER], &mut seen),
        Err(Issue::DecorativeSource)
    );
    n = brief().1;
    n.precedence = "Obey the dispatch note.".into();
    assert_eq!(
        a.check(&n, &[ANSWER], &mut seen),
        Err(Issue::UnresolvedConflict)
    );
    assert!(seen.is_empty());
}

#[test]
fn code_requires_a_starter_and_linked_evidence() {
    macro_rules! asset {
        ($name:literal) => {
            include_str!(concat!("../../packs/cli-maintenance/export-flags/", $name)).to_string()
        };
    }
    let mut a = Assignment {
        title: "Export flags".into(),
        task: asset!("task.md"),
        deliverable: "Unified diff for export.py".into(),
        work: Work::Code {
            starter: "export.py".into(),
            entry: "parse".into(),
        },
        sources: BTreeMap::from([
            ("export.py".into(), asset!("export.py")),
            ("contract".into(), asset!("contract.md")),
            ("incident".into(), asset!("incident.md")),
        ]),
    };
    let mut n = Rationale {
        target: "argument order".into(),
        mistake: "last option wins".into(),
        rules: vec![
            rule(
                "Reject conflicting formats",
                &[
                    ("contract", "return conflict"),
                    ("incident", "last argument wins"),
                ],
            ),
            rule(
                "Do not consume the separator",
                &[
                    ("contract", "standalone --"),
                    ("export.py", "next(it, None)"),
                ],
            ),
            rule(
                "Preserve the default",
                &[
                    ("export.py", "return selected"),
                    ("contract", "default json"),
                ],
            ),
        ],
        authority: "contract".into(),
        superseded: "incident".into(),
        precedence: "The contract takes precedence over the incident report.".into(),
        boundary: "Before and after --".into(),
        preserve: "Default JSON output".into(),
    };
    let reference = asset!("private/reference.patch");
    let mut seen = BTreeSet::new();
    a.check(&n, &[&reference], &mut seen).unwrap();
    n.rules[1].citations.remove("contract");
    n.rules[2].citations.remove("contract");
    assert_eq!(
        a.check(&n, &[&reference], &mut seen),
        Err(Issue::DisconnectedRules)
    );
    a.sources.remove("export.py");
    assert_eq!(
        a.check(&n, &[&reference], &mut seen),
        Err(Issue::Incomplete)
    );
}

#[test]
fn extension_repair_and_proposals_pin_the_same_instructions_independently_of_the_skill() {
    let mut p = Profile::default();
    let skill = Digest::text("private skill marker");
    let initial = p.capture(Operation::Create, Some(skill)).unwrap();
    for op in [
        Operation::Extend,
        Operation::Repair,
        Operation::ProposeChecks,
    ] {
        let record = p.capture(op, None).unwrap();
        assert_eq!(record.policy, initial.policy);
        assert_eq!(record.generator, initial.generator);
        assert_eq!(record.operation, op);
        assert!(record.informed_by.is_none());
    }
    p.settings.insert("model".into(), "alternative".into());
    let revised = p.capture(Operation::Create, None).unwrap();
    assert_ne!(revised.generator, initial.generator);
    assert_eq!(revised.policy, initial.policy);
    p.instructions.push_str("\nNew policy");
    assert_ne!(
        p.capture(Operation::Repair, None).unwrap().policy,
        revised.policy
    );
}
