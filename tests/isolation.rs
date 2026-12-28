use mdbench::{
    draft::{Conditions, Draft, Setup},
    input::{Root, Skill},
    pack::{Pack, Verifier},
    plan::{Block, Preview, prepare},
};
use std::path::Path;

fn builtin() -> Pack {
    let path = Path::new("packs/cli-maintenance").canonicalize().unwrap();
    Pack::load(&Root::open(&path).unwrap(), None).unwrap()
}

#[test]
fn declared_capabilities_and_image_ids_never_qualify_a_host() {
    let pack = builtin();
    let setup = Setup {
        conditions: Conditions::WithoutSkill,
        ..Setup::default()
    };
    let draft = Draft::select(&[&pack], setup, |_, _| true).unwrap();
    let mut options = Preview::default();
    let simulated = prepare(&draft, &pack, &Skill::NoSkill, &options).unwrap();
    assert!(simulated.simulated());
    for verifier in [Verifier::IsolatedPatchV1, Verifier::ExactV1] {
        options.capabilities.verifier = verifier;
        for digest in ["a", "b"] {
            options
                .capabilities
                .images
                .insert(format!("sha256:{}", digest.repeat(64)));
            assert_eq!(
                prepare(&draft, &pack, &Skill::NoSkill, &options),
                Err(Block::Environment)
            );
        }
    }
}

#[test]
fn every_control_uses_one_public_input_and_a_separate_comparison() {
    use mdbench::verify::check_one;
    use std::collections::BTreeSet;
    let pack = builtin();
    let mut calls = 0;
    for case in &pack.manifest().cases {
        let recording = pack.recording(&case.id).unwrap();
        assert!(recording.examples.len() >= 9);
        let mut failures = BTreeSet::new();
        for control in &recording.controls {
            let mut missed = BTreeSet::new();
            for example in &recording.examples {
                // Only the test harness can look up the recorded response.
                let response = control
                    .misses
                    .iter()
                    .find(|m| m.example == example.id)
                    .map_or(&example.expected, |m| &m.observed);
                let response = serde_json::to_vec(response).unwrap();
                let input = serde_json::to_vec(&example.input).unwrap();
                let result = check_one(example, |frame| {
                    calls += 1;
                    assert_eq!(frame, input);
                    Some(response)
                })
                .unwrap();
                if !result {
                    missed.insert(&example.check);
                }
            }
            match control.role.as_str() {
                "reference" | "alternative" => assert!(missed.is_empty()),
                "starter" => assert!(!missed.is_empty()),
                "mistake_a" | "mistake_b" => assert!(!missed.is_empty() && failures.insert(missed)),
                _ => panic!("unexpected control"),
            }
        }
        assert_eq!(failures.len(), 2);
    }
    assert_eq!(calls, 114 * 5);
}
#[test]
fn ambiguous_or_missing_output_cannot_be_a_failure_or_a_score() {
    use mdbench::verify::check_one;
    let records = builtin().recording("conflicting-rows").unwrap();
    let tie = records.examples.iter().find(|e| e.id == "tie").unwrap();
    let mut valid = br#"{"conflict":"A"}"#.to_vec();
    valid.resize(mdbench::input::FILE_LIMIT, b' ');
    assert_eq!(check_one(tie, |_| Some(valid.clone())), Some(true));
    valid.push(b' ');
    assert_eq!(
        check_one(tie, |_| Some(br#"{"score":10}"#.to_vec())),
        Some(false)
    );
    for response in [
        None,
        Some(vec![255]),
        Some(br#"{"conflict":"B","conflict":"A"}"#.to_vec()),
        Some(valid),
    ] {
        assert_eq!(check_one(tie, |_| response), None);
    }
}
