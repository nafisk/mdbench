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
