use mdbench::{
    identity::ActivityId,
    input::{Error as InputError, Root},
    pack::{Error, Pack, Track},
};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::DirBuilderExt, path::PathBuf};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", ActivityId::new().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        for file in fs::read_dir("tests/fixtures/packs/mini").unwrap() {
            let file = file.unwrap();
            fs::copy(file.path(), dir.join(file.file_name())).unwrap();
        }
        Self(dir)
    }
    fn write(&self, file: &str, data: &str) {
        fs::write(self.0.join(file), data).unwrap();
    }
    fn manifest(&self) -> Value {
        serde_json::from_str(include_str!("fixtures/packs/mini/pack.json")).unwrap()
    }
    fn open(&self) -> Root {
        Root::open(&self.0).unwrap()
    }
    fn load(&self) -> Result<Pack, Error> {
        Pack::load(&self.open(), None)
    }
    fn edit(&self, change: impl FnOnce(&mut Value)) -> Result<Pack, Error> {
        let mut body = self.manifest();
        change(&mut body);
        self.write("pack.json", &body.to_string());
        self.load()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn namespaced_pins_are_independent_of_display_tags() {
    let f = Fixture::new();
    let a = f.load().unwrap();
    assert_eq!(a.manifest().track, Track::Challenge);
    assert!(!a.manifest().terms.redistribute);
    let renamed = f.edit(|m| m["release"] = json!("renamed")).unwrap();
    assert_eq!(a.revision(), renamed.revision());
    let b = f.edit(|m| m["source"] = json!("other/restore")).unwrap();
    assert_ne!(a.revision(), b.revision());
    assert_ne!(a.case_revision("restore"), b.case_revision("restore"));
    assert!(matches!(
        Pack::load(&f.open(), Some(a.revision())),
        Err(Error::WrongRevision)
    ));
    assert_eq!(a.review_asset("reference.txt"), Some("A,3\n"));
}

fn only_restore_changed(before: &Pack, after: &Pack) {
    assert_ne!(before.revision(), after.revision());
    assert_ne!(
        before.case_revision("restore"),
        after.case_revision("restore")
    );
    assert_eq!(
        before.case_revision("control"),
        after.case_revision("control")
    );
}

#[test]
fn every_reachable_asset_is_pinned_including_transitive_and_private_data() {
    let f = Fixture::new();
    let original = f.load().unwrap();
    for file in [
        "assignment.md",
        "events.csv",
        "starter.txt",
        "common.md",
        "terms.md",
        "environment.md",
        "reference.txt",
    ] {
        let old = original.review_asset(file).unwrap();
        f.write(file, &format!("{old}change"));
        only_restore_changed(&original, &f.load().unwrap());
        assert_eq!(original.review_asset(file), Some(old));
        f.write(file, old);
    }
    assert_eq!(original.revision(), f.load().unwrap().revision());
}

#[test]
fn verifier_environment_checks_metrics_and_validation_are_material() {
    let f = Fixture::new();
    let original = f.load().unwrap();
    for (key, change) in [
        ("/image", json!(format!("sha256:{}", "1".repeat(64)))),
        (
            "/checks/0/description",
            json!("Choose the earliest revision."),
        ),
        ("/verifier", json!("isolated_patch_v1")),
        ("/validation", json!("external_v1")),
        ("/policy/native/0/unit", json!("s")),
        ("/policy/native/0/rule/direction", json!("higher")),
        ("/policy", json!("exact")),
    ] {
        let changed = f
            .edit(|m| *m["cases"][0].pointer_mut(key).unwrap() = change)
            .unwrap();
        only_restore_changed(&original, &changed);
    }
}

#[test]
fn incomplete_executable_and_conflicting_declarations_never_activate() {
    let f = Fixture::new();
    for (key, value) in [
        ("/schema", json!(2)),
        ("/assets/0/path", json!("../outside")),
        ("/assets/1/includes", json!(["assignment.md"])),
        ("/assets/0/includes", json!(["reference.txt"])),
        ("/assets/3/path", json!("starter.txt")),
        ("/cases/0/image", json!("runner:latest")),
        ("/cases/0/verifier", json!("shell")),
        ("/cases/0/checks/0/kind", json!("command")),
        ("/cases/1/id", json!("restore")),
        ("/cases/0/policy/native", json!([])),
    ] {
        assert!(
            f.edit(|m| *m.pointer_mut(key).unwrap() = value).is_err(),
            "{key}"
        );
    }
    assert!(matches!(
        f.edit(|m| m["cases"][0]["command"] = json!("ignored")),
        Err(Error::Schema)
    ));
    assert!(matches!(
        f.edit(|m| {
            let measures = m["cases"][0]["policy"]["native"].as_array_mut().unwrap();
            measures.push(measures[0].clone());
        }),
        Err(Error::InvalidCase)
    ));
    f.write("pack.json", &f.manifest().to_string());
    fs::remove_file(f.0.join("reference.txt")).unwrap();
    assert!(f.load().is_err());
}

#[test]
fn guard_covers_decoded_strings_and_private_references() {
    let f = Fixture::new();
    let raw = f
        .manifest()
        .to_string()
        .replace("Restore a record", r"API\u005fKEY=synthetic-example");
    f.write("pack.json", &raw);
    assert!(matches!(f.load(), Err(Error::Input(InputError::Sensitive))));
    f.write("pack.json", &f.manifest().to_string());
    f.write("reference.txt", "token=synthetic-example");
    assert!(matches!(f.load(), Err(Error::Input(InputError::Sensitive))));
}

#[test]
fn public_projection_cannot_cross_case_or_visibility_boundaries() {
    let f = Fixture::new();
    let pack = f.load().unwrap();
    let files = pack.public_files("restore").unwrap();
    assert!(files.contains_key("terms.md"));
    assert!(!files.contains_key("reference.txt"));
    assert!(!files.contains_key("control.md"));
    assert!(pack.public_files("missing").is_none());
    f.write(
        "pack.json",
        &include_str!("fixtures/packs/mini/pack.json")
            .replace(r#""schema": 1"#, r#""schema": 1, "schema": 1"#),
    );
    assert!(matches!(f.load(), Err(Error::Schema)));
}
