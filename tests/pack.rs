//! Static evidence checks only. Never run a starter, a patch or an imported command.
use mdbench::{identity::ActivityId, input::Root, pack::Pack};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

const BASE: &str = "packs/cli-maintenance";
fn pack() -> Pack {
    let root = Root::open(&Path::new(BASE).canonicalize().unwrap()).unwrap();
    Pack::load(&root, None).unwrap()
}

struct Copy(PathBuf);
impl Copy {
    fn new() -> Self {
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", ActivityId::new().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        let p = pack();
        let copy = |name: &str| {
            let target = path.join(name);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(Path::new(BASE).join(name), target).unwrap();
        };
        copy("pack.json");
        for a in &p.manifest().assets {
            copy(&a.path);
        }
        Self(path)
    }
    fn read(&self) -> Pack {
        Pack::load(&Root::open(&self.0).unwrap(), None).unwrap()
    }
    fn edit(&self, path: &str, f: impl FnOnce(&mut Value)) {
        let mut v: Value =
            serde_json::from_str(&fs::read_to_string(Path::new(BASE).join(path)).unwrap()).unwrap();
        f(&mut v);
        fs::write(self.0.join(path), v.to_string()).unwrap();
    }
}
impl Drop for Copy {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn all_recordings_have_distinct_decisions_and_private_controls() {
    let p = pack();
    let mut decisions = BTreeSet::new();
    for c in &p.manifest().cases {
        assert!(decisions.insert(&c.behavior));
        let public = p.public_files(&c.id).unwrap();
        assert!(
            c.private
                .iter()
                .all(|name| !public.contains_key(name.as_str()))
        );
        let recording = p
            .recording(&c.id)
            .unwrap_or_else(|e| panic!("{} {e:?}", c.id));
        assert!(recording.examples.len() >= 9);
        assert_eq!(recording.controls.len(), 5);
    }
}

#[test]
fn newer_revision_supersedes_a_conflict_but_a_repeat_does_not() {
    let r = pack().recording("conflicting-rows").unwrap();
    let expected = |id: &str| &r.examples.iter().find(|e| e.id == id).unwrap().expected;
    assert_eq!(expected("tie"), &json!({"conflict":"A"}));
    assert_eq!(expected("copy"), &json!([["A", 3, "Ada"]]));
    assert_eq!(expected("superseded"), &json!([["A", 4, "Zoe"]]));
    assert_eq!(expected("repeat-after-tie"), expected("tie"));
}

#[test]
fn invalid_recorded_evidence_blocks_fixture_activation() {
    let dir = Copy::new();
    let id = "conflicting-rows";
    let path = "conflicting-rows/private/records.json";
    for edit in [
        (|v: &mut Value| {
            v["controls"].as_array_mut().unwrap().pop();
        }) as fn(&mut Value),
        |v| v["examples"].as_array_mut().unwrap().truncate(8),
        |v| v["examples"][3]["category"] = json!("control"),
        |v| v["examples"][0]["input"] = v["examples"][1]["input"].clone(),
        |v| v["controls"][0]["misses"] = json!([]),
        |v| v["controls"][2]["misses"] = v["controls"][0]["misses"].clone(),
        |v| v["controls"][4]["misses"] = v["controls"][3]["misses"].clone(),
        |v| v["simulated"] = json!(false),
    ] {
        dir.edit(path, edit);
        assert!(dir.read().recording(id).is_err());
    }
}

#[test]
fn altered_public_inputs_and_private_patches_only_invalidate_their_own_case() {
    let baseline = pack();
    let dir = Copy::new();
    for case in &baseline.manifest().cases {
        for path in [&case.sources[0], &case.private[0]] {
            let file = dir.0.join(path);
            let original = fs::read_to_string(&file).unwrap();
            fs::write(&file, format!("{original}unexpected edit\n")).unwrap();
            let updated = dir.read();
            assert_ne!(baseline.revision(), updated.revision());
            for candidate in &baseline.manifest().cases {
                let id = &candidate.id;
                let changed = id == &case.id;
                assert_eq!(
                    baseline.case_revision(id) != updated.case_revision(id),
                    changed,
                    "{path} -> {id}"
                );
                assert_eq!(updated.recording(id).is_err(), changed, "{path} -> {id}");
            }
            fs::write(file, original).unwrap();
        }
    }
}

#[test]
fn every_case_requires_all_categories_and_nine_unique_inputs() {
    let p = pack();
    let dir = Copy::new();
    for case in &p.manifest().cases {
        let path = format!("{}/private/records.json", case.id);
        dir.edit(&path, |v| v["examples"].as_array_mut().unwrap().truncate(8));
        assert!(dir.read().recording(&case.id).is_err());
        for category in [
            "defect",
            "control",
            "below",
            "above",
            "regression",
            "unseen",
        ] {
            dir.edit(&path, |v| {
                for ex in v["examples"].as_array_mut().unwrap() {
                    if ex["category"] == category {
                        ex["category"] = json!(if category == "control" {
                            "regression"
                        } else {
                            "control"
                        });
                    }
                }
            });
            assert!(
                dir.read().recording(&case.id).is_err(),
                "{} {category}",
                case.id
            );
        }
        dir.edit(&path, |_| ());
    }
}

#[test]
fn non_ascii_boundaries_and_reordered_events_keep_their_recorded_meaning() {
    let p = pack();
    for (case, example, expected) in [
        ("unicode-labels", "double", json!("a\u{301}\u{327}")),
        ("unicode-labels", "gap", json!("a")),
        ("stream-resume", "sticky", json!(6)),
        ("stream-resume", "hole", json!(11)),
        ("duplicate-events", "refresh", json!([0, 2])),
        ("duplicate-events", "off", json!([0, 1])),
    ] {
        let recording = p.recording(case).unwrap();
        let found = recording.examples.iter().find(|e| e.id == example).unwrap();
        assert_eq!(found.expected, expected, "{case} {example}");
    }
}

#[test]
fn the_offline_release_is_ordered_and_cannot_certify_live_patches() {
    use mdbench::pack::{Deliverable, Verifier};
    let expected = [
        "export-flags",
        "conflicting-rows",
        "retry-budget",
        "partial-writes",
        "unicode-labels",
        "stream-resume",
        "duplicate-events",
        "empty-input",
        "atomic-export",
        "interrupted-import",
    ];
    let p = pack();
    let cases = &p.manifest().cases;
    assert_eq!(cases.len(), expected.len());
    let mut count = 0;
    for (case, id) in cases.iter().zip(expected) {
        assert_eq!(case.id, id);
        assert_eq!(case.deliverable, Deliverable::Patch);
        assert_eq!(case.verifier, Verifier::RecordedV1);
        assert!(case.image.is_none());
        let recording = p.recording(id).unwrap();
        count += recording.examples.len();
        let public = p.public_files(id).unwrap();
        assert!(public.keys().all(|path| !path.contains("/private/")));
        assert_eq!(
            recording.examples[0].input,
            serde_json::from_str::<Value>(public[case.sources[2].as_str()]).unwrap()
        );
    }
    assert!(count >= 112);
}

#[test]
fn removing_any_required_finding_blocks_its_case() {
    let dir = Copy::new();
    for (i, case) in pack().manifest().cases.iter().enumerate() {
        for (j, check) in case.checks.iter().enumerate() {
            if check.improvement {
                continue;
            }
            dir.edit("pack.json", |m| {
                m["cases"][i]["checks"].as_array_mut().unwrap().remove(j);
            });
            assert!(
                dir.read().recording(&case.id).is_err(),
                "{} {}",
                case.id,
                check.id
            );
        }
    }
}

#[test]
fn timestamp_boundaries_and_text_normalization_are_scored_independently() {
    let p = pack();
    let r = p.recording("duplicate-events").unwrap();
    for (role, criterion) in [("mistake_a", "window"), ("mistake_b", "clock")] {
        let control = r.controls.iter().find(|c| c.role == role).unwrap();
        for miss in &control.misses {
            let probe = r.examples.iter().find(|ex| ex.id == miss.example).unwrap();
            assert_eq!(probe.check, criterion);
        }
    }
    let ordered = r.examples.iter().find(|e| e.id == "interleaved").unwrap();
    assert_eq!(ordered.expected, json!([0, 1, 2]));
    assert_eq!(ordered.check, "order");
    let r = p.recording("unicode-labels").unwrap();
    let accent = r.examples.iter().find(|e| e.id == "decomposed").unwrap();
    assert_eq!(accent.check, "preserve");
    assert_eq!(accent.expected, json!("e\u{301}"));
    assert_ne!(accent.expected, json!("é"));
}
