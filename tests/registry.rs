use mdbench::{
    identity::{ActivityId, Digest},
    input::Root,
    pack::{Pack, registry::Action},
    store::{Error, Store},
};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", ActivityId::new().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let base = Path::new("tests/fixtures/packs/mini");
        for entry in fs::read_dir(base).unwrap() {
            let e = entry.unwrap();
            fs::copy(e.path(), dir.join(e.file_name())).unwrap();
        }
        Self(dir)
    }
    fn store(&self) -> Store {
        Store::open(&self.0.join("store")).unwrap()
    }
    fn root(&self) -> Root {
        Root::open(&self.0).unwrap()
    }
    fn pack(&self, source: &str, cache: bool, parent: Option<(Digest, bool)>) -> Pack {
        let mut m: Value =
            serde_json::from_str(include_str!("fixtures/packs/mini/pack.json")).unwrap();
        m["source"] = json!(source);
        m["terms"]["cache"] = json!(cache);
        if let Some((digest, replaces)) = parent {
            m["lineage"] = json!([{"case":"restore","parent":digest,"replaces":replaces,"changes":"Updated instructions"}]);
        }
        self.write("pack.json", &m.to_string());
        Pack::load(&self.root(), None).unwrap()
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn assert_absent(&self, marker: &str) {
        for entry in fs::read_dir(self.0.join("store")).unwrap() {
            let data = fs::read(entry.unwrap().path()).unwrap();
            assert!(!data.windows(marker.len()).any(|b| b == marker.as_bytes()));
        }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
fn id(p: &Pack) -> Digest {
    p.case_revision("restore").unwrap()
}

#[test]
fn active_names_and_immutable_pins_are_separate() {
    let f = Fixture::new();
    let mut db = f.store();
    let a = f.pack("a", true, None);
    let b = f.pack("b", true, None);
    db.install_pack(&a).unwrap();
    db.install_pack(&b).unwrap();
    f.write("starter.txt", "changed under same tag");
    let newer = f.pack("a", true, None);
    db.install_pack(&newer).unwrap();
    assert_ne!(a.revision(), newer.revision());
    let changes = db.pack_changes(a.revision(), newer.revision()).unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].upstream, "restore");
    assert_eq!(changes[0].replaces, None);
    assert!(db.pack_changes(b.revision(), newer.revision()).is_err());
    assert_eq!(db.installed().unwrap()[0].revision, newer.revision());
    db.remove_pack("a").unwrap();
    assert_eq!(db.installed().unwrap().len(), 1);
    assert_eq!(db.installed().unwrap()[0].revision, b.revision());
    for p in [&a, &b, &newer] {
        let loaded = db.pinned_pack(p.revision(), None).unwrap();
        assert_eq!(loaded.revision(), p.revision());
        assert_eq!(
            loaded.review_asset("starter.txt"),
            p.review_asset("starter.txt")
        );
    }
}

#[test]
fn restricted_data_and_unsafe_inputs_do_not_reach_storage() {
    let f = Fixture::new();
    let mut db = f.store();
    let marker = "marker-only-inside-restricted-asset";
    f.write("reference.txt", marker);
    let restricted = f.pack("private", false, None);
    let pin = restricted.revision();
    db.install_pack(&restricted).unwrap();
    assert!(matches!(db.pinned_pack(pin, None), Err(Error::Missing)));
    assert!(db.pinned_pack(pin, Some(&f.root())).is_ok());
    f.write("reference.txt", "changed");
    assert!(
        db.pinned_file(pin, "reference.txt", Some(&f.root()))
            .is_err()
    );
    assert!(db.pinned_file(pin, "starter.txt", Some(&f.root())).is_ok());
    f.write("starter.txt", "API_KEY=synthetic-never-persist");
    assert!(Pack::load(&f.root(), None).is_err());
    assert_eq!(db.installed().unwrap()[0].revision, pin);
    f.assert_absent(marker);
    f.assert_absent("synthetic-never-persist");
}

#[test]
fn notices_follow_forks_even_when_a_parent_is_uninstalled() {
    let f = Fixture::new();
    let mut db = f.store();
    let a = f.pack("a", true, None);
    db.install_pack(&a).unwrap();
    let b = f.pack("b", true, Some((id(&a), false)));
    db.install_pack(&b).unwrap();
    let c = f.pack("c", true, Some((id(&b), false)));
    db.install_pack(&c).unwrap();
    let first = db
        .notify_case(id(&a), Action::Quarantine, "reference exposed")
        .unwrap();
    db.remove_pack("b").unwrap();
    drop(db);
    let mut db = f.store();
    assert_eq!(db.case_notices(id(&c)).unwrap()[0].number, first);
    let allowed = db.auto_eligible(c.revision()).unwrap();
    assert!(allowed.contains("control") && !allowed.contains("restore"));
    let unrelated = f.pack("unrelated", true, None);
    db.install_pack(&unrelated).unwrap();
    assert!(
        db.auto_eligible(unrelated.revision())
            .unwrap()
            .contains("restore")
    );
    let erased = f.pack("c", true, None);
    assert_eq!(db.install_pack(&erased), Err(Error::UnsafeData));
    assert!(
        !db.installed()
            .unwrap()
            .iter()
            .any(|p| p.revision == erased.revision())
    );
    assert!(db.pinned_pack(erased.revision(), None).is_err());
    db.notify_case(id(&unrelated), Action::Retire, "superseded")
        .unwrap();
    assert!(
        !db.auto_eligible(unrelated.revision())
            .unwrap()
            .contains("restore")
    );
    assert_eq!(
        db.case_notices(id(&unrelated)).unwrap()[0].action,
        Action::Retire
    );
}

#[test]
fn clearance_is_specific_to_a_declared_successor_and_one_notice() {
    let f = Fixture::new();
    let mut db = f.store();
    let a = f.pack("origin", true, None);
    db.install_pack(&a).unwrap();
    let leak = db
        .notify_case(id(&a), Action::Quarantine, "leaked")
        .unwrap();
    let second = db
        .notify_case(id(&a), Action::Quarantine, "bad example")
        .unwrap();
    let fork = f.pack("fork", true, Some((id(&a), false)));
    db.install_pack(&fork).unwrap();
    assert!(db.review_fix(id(&fork), leak, "ordinary fork").is_err());
    f.write("reference.txt", "reviewed successor");
    let successor = f.pack("origin", true, Some((id(&a), true)));
    db.install_pack(&successor).unwrap();
    let changes = db.pack_changes(a.revision(), successor.revision()).unwrap();
    assert_eq!(changes[0].replaces, Some(id(&a)));
    for number in [leak, second] {
        assert!(
            !db.auto_eligible(successor.revision())
                .unwrap()
                .contains("restore")
        );
        db.review_fix(id(&successor), number, "verified replacement")
            .unwrap();
    }
    assert!(
        db.auto_eligible(successor.revision())
            .unwrap()
            .contains("restore")
    );
    assert_eq!(db.case_notices(id(&a)).unwrap().len(), 2);
    assert_eq!(db.case_notices(id(&fork)).unwrap().len(), 2);
    let late = db
        .notify_case(id(&a), Action::Quarantine, "new concern")
        .unwrap();
    assert_eq!(db.case_notices(id(&successor)).unwrap()[0].number, late);
    let direct = db
        .notify_case(id(&successor), Action::Quarantine, "own issue")
        .unwrap();
    assert!(
        db.review_fix(id(&successor), direct, "cannot self-clear")
            .is_err()
    );
}
