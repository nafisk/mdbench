use mdbench::{
    identity::{ActivityId, Digest},
    input::{FILE_LIMIT, Root},
    pack::Pack,
    patch::{Error::*, Files, apply, capture},
};
use std::{fs, os::unix::fs::symlink, path::Path};

fn starter() -> Files {
    [
        ("src/a".into(), "a\nb\nc\nd\n".into()),
        ("src/b".into(), "keep\n".into()),
    ]
    .into()
}
const GOOD: &str = "--- a/src/a\n+++ b/src/a\n@@ -1 +1,2 @@\n-a\n+α\n+extra\n@@ -4 +5 @@\n-d\n+δ\n";
#[test]
fn applies_once_to_the_unchanged_starter_and_binds_all_three_manifests() {
    let files = starter();
    let result = apply(&files, &["src/a"], GOOD.as_bytes()).unwrap();
    assert_eq!(result.files["src/a"], "α\nextra\nb\nc\nδ\n");
    assert_eq!(result.files["src/b"], "keep\n");
    assert_ne!(result.result, result.starter);
    assert_eq!(result.patch, Digest::bytes(GOOD.as_bytes()));
    assert_eq!(
        apply(&result.files, &["src/a"], GOOD.as_bytes()),
        Err(InvalidPatch)
    );
    assert_eq!(files, starter());
    let patch = format!("{GOOD}--- a/src/b\n+++ b/src/b\n@@ -1,0 +2 @@\n+more\n");
    assert_eq!(
        apply(&files, &["src/a", "src/b"], patch.as_bytes())
            .unwrap()
            .files["src/b"],
        "keep\nmore\n"
    );
    let last =
        "--- a/src/b\n+++ b/src/b\n@@ -1 +1 @@\n-keep\n+tail\n\\ No newline at end of file\n";
    assert_eq!(
        apply(&files, &["src/b"], last.as_bytes()).unwrap().files["src/b"],
        "tail"
    );
}

#[test]
fn rejects_uncertain_targets_bad_hunks_and_nontext() {
    let reject = |p: &[u8]| assert_eq!(apply(&starter(), &["src/a"], p), Err(InvalidPatch));
    for bad in [
        GOOD.replace("src/a", "/src/a"),
        GOOD.replace("src/a", "../a"),
        GOOD.replace("src/a", "src//a"),
        GOOD.replace("src/a", "src/b"),
        GOOD.replace("+++ b/src/a", "+++ b/src/b"),
        GOOD.repeat(2),
        GOOD.replace("-4 +5", "-1 +1"),
        GOOD.replace("-4 +5", "-4 +4"),
        GOOD.replace("-4 +5", "-3 +4"),
        GOOD.replace("-a\n", " x\n"),
        GOOD.replace("-1 +1,2", "-1 +1,1"),
        GOOD.replace("-1 +1,2", "-18446744073709551615,2 +1,2"),
        format!("old mode 100644\nnew mode 100755\n{GOOD}"),
        format!("{GOOD}GIT binary patch\n"),
        format!("{GOOD}\0\n"),
        GOOD.replace("@@ -4", "@@ -0"),
    ] {
        reject(bad.as_bytes())
    }
    reject(&[255, 10]);
    reject(&vec![b'\n'; FILE_LIMIT + 1]);
    assert_eq!(
        apply(&starter(), &["missing"], GOOD.as_bytes()),
        Err(Unavailable)
    );
}

#[test]
fn missing_capture_and_escaping_links_are_verifier_failures() {
    let path = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(ActivityId::new().unwrap().to_string());
    fs::create_dir_all(path.join("root")).unwrap();
    fs::write(path.join("outside"), "private").unwrap();
    symlink("../outside", path.join("root/link")).unwrap();
    fs::write(path.join("root/a"), "plain").unwrap();
    let root = Root::open(&path.join("root")).unwrap();
    for names in [
        vec!["link"],
        vec!["missing"],
        vec!["../outside"],
        vec!["a", "A"],
    ] {
        assert_eq!(capture(&root, &names), Err(Unavailable));
    }
    assert_eq!(capture(&root, &["a"]).unwrap()["a"], "plain");
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn applies_every_bundled_control_without_executing_any() {
    let root = Root::open(&Path::new("packs/cli-maintenance").canonicalize().unwrap()).unwrap();
    let pack = Pack::load(&root, None).unwrap();
    let mut count = 0;
    for case in &pack.manifest().cases {
        let path = case.starter.as_ref().unwrap();
        let name = path.rsplit('/').next().unwrap();
        let source = pack.public_files(&case.id).unwrap()[path.as_str()];
        let files = [(name.to_string(), source.to_string())].into();
        for control in pack.recording(&case.id).unwrap().controls {
            if let Some(p) = control.patch {
                let patch = pack.review_asset(&p).unwrap();
                apply(&files, &[name], patch.as_bytes()).unwrap_or_else(|e| panic!("{p} {e:?}"));
                count += 1;
            }
        }
    }
    assert_eq!(count, 40);
}
