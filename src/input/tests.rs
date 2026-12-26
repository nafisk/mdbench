use super::*;
use crate::identity::ActivityId;
use std::{
    fs as disk,
    os::unix::{
        fs::{DirBuilderExt, symlink},
        net::UnixListener,
    },
    path::PathBuf,
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", ActivityId::new().unwrap()));
        disk::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
    fn root(&self) -> Root {
        Root::open(&self.0).unwrap()
    }
    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        disk::write(self.0.join(path), bytes).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        disk::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn snapshots_keep_exact_bytes_and_only_the_reviewed_files() {
    let dir = Fixture::new();
    disk::create_dir(dir.0.join("pony")).unwrap();
    let text = "first\r\nsecond\n";
    dir.write("pony/SKILL.md", text);
    dir.write("pony/guide.txt", "example");
    dir.write("pony/unrelated", "not included");
    let root = dir.root();
    let snapshot = root.skill("pony", &["guide.txt"]).unwrap();
    assert_eq!(snapshot.source(), Some("pony/SKILL.md"));
    assert_eq!(snapshot.files().len(), 1);
    let id = snapshot.digest("instruction");
    assert_eq!(
        root.skill("pony/SKILL.md", &["guide.txt"])
            .unwrap()
            .digest("instruction"),
        id
    );
    dir.write("pony/SKILL.md", "updated");
    dir.write("pony/guide.txt", "other");
    assert_eq!(snapshot.markdown(), text);
    assert_eq!(snapshot.files()["guide.txt"], "example");
    assert_eq!(snapshot.digest("instruction"), id);
    assert_ne!(
        root.skill("pony", &["guide.txt"])
            .unwrap()
            .digest("instruction"),
        id
    );
    let pasted = Snapshot::paste(text.as_bytes()).unwrap();
    assert_eq!(pasted.source(), None);
    assert_eq!(pasted.markdown(), text);
}

#[test]
fn conflicting_and_protected_names_fail_before_capture() {
    for path in [
        "../outside",
        "/absolute",
        "foo//file",
        "bar/./baz",
        "C:\\temp",
        ".env",
        "secrets/.ssh/config",
        "\x1b[2J",
    ] {
        assert!(check_path(path).is_err());
    }
    for pair in [
        ["a", "a"],
        ["a", "a/b"],
        ["Guide", "guide"],
        ["é", "e\u{301}"],
        ["ß", "ss"],
    ] {
        assert_eq!(check_names(pair), Err(Error::Conflict));
    }
    let dir = Fixture::new();
    dir.write("source.md", "intro");
    assert!(matches!(
        dir.root().skill("source.md", &["skill.MD"]),
        Err(Error::Conflict)
    ));
}

#[test]
fn rejects_links_and_special_files_without_a_writer() {
    let dir = Fixture::new();
    let root = dir.root();
    fs::mkfifoat(&root.0, "pipe", Mode::RUSR | Mode::WUSR).unwrap();
    let _socket = UnixListener::bind(dir.0.join("sock")).unwrap();
    dir.write("file", "ok");
    disk::hard_link(dir.0.join("file"), dir.0.join("hard")).unwrap();
    symlink("file", dir.0.join("link")).unwrap();
    disk::create_dir(dir.0.join("sub")).unwrap();
    for name in ["pipe", "sock", "hard", "link", "sub"] {
        assert_eq!(root.read(name, 10), Err(Error::Path));
    }
}

#[test]
fn replacing_an_ancestor_after_the_first_chunk_aborts_capture() {
    let dir = Fixture::new();
    let other = Fixture::new();
    disk::create_dir(dir.0.join("sub")).unwrap();
    dir.write("sub/file", "A".repeat(8192));
    other.write("file", "B".repeat(8192));
    let root = dir.root();
    let result = root.read_checked("sub/file", 8192, || {
        disk::rename(dir.0.join("sub"), dir.0.join("old")).unwrap();
        symlink(&other.0, dir.0.join("sub")).unwrap();
    });
    assert!(result.is_err());
    assert!(root.read("sub/file", 8192).is_err());
    assert!(Root::open(&dir.0.join("sub")).is_err());
}

#[test]
fn mid_read_replacement_or_truncation_is_not_a_snapshot() {
    let dir = Fixture::new();
    for replace in [false, true] {
        dir.write("file", "A".repeat(8192));
        let result = dir.root().read_checked("file", 8192, || {
            if replace {
                dir.write("new", "B".repeat(8192));
                disk::rename(dir.0.join("new"), dir.0.join("file")).unwrap();
            } else {
                dir.write("file", "short");
            }
        });
        assert_eq!(result, Err(Error::Changed));
    }
}

#[test]
fn invalid_replacement_never_becomes_an_empty_skill_or_overwrites_a_draft() {
    let dir = Fixture::new();
    dir.write("SKILL.md", "current");
    dir.write("empty.md", "  \n");
    dir.write("good", "guide");
    dir.write("bad", "API_KEY=synthetic-test-marker");
    let root = dir.root();
    let mut draft = Skill::Reviewed(root.skill(".", &[]).unwrap());
    let replace = |slot: &mut Skill| -> Result<()> {
        *slot = Skill::Reviewed(root.skill(".", &["good", "bad"])?);
        Ok(())
    };
    let error = replace(&mut draft).unwrap_err();
    assert_eq!(error, Error::Sensitive);
    assert!(!format!("{error:?} {error}").contains("synthetic-test-marker"));
    assert!(matches!(root.skill("empty.md", &[]), Err(Error::Empty)));
    let Skill::Reviewed(saved) = draft else {
        panic!("lost draft")
    };
    assert!(saved.files().is_empty());
    assert_eq!(saved.markdown(), "current");
    assert_eq!(saved.source(), Some("SKILL.md"));
}

#[test]
fn stdin_and_decoded_fields_share_the_guard() {
    for text in [
        "Bearer synthetic-test-marker",
        "-----BEGIN PRIVATE KEY-----",
        "{\"password\" :\n \"example\"}",
        "sk-syntheticnotreal",
        "token=example",
    ] {
        assert_eq!(check_text(text), Err(Error::Sensitive));
        assert!(matches!(
            Snapshot::paste(text.as_bytes()),
            Err(Error::Sensitive)
        ));
    }
    assert!(matches!(
        Snapshot::paste(&[0xff][..]),
        Err(Error::InvalidText)
    ));
    assert!(matches!(Snapshot::paste(&b"  "[..]), Err(Error::Empty)));
    assert!(matches!(
        Snapshot::paste(io::repeat(b'a')),
        Err(Error::TooLarge)
    ));
    assert!(Snapshot::paste(vec![b'x'; FILE_LIMIT].as_slice()).is_ok());
}

#[test]
fn paste_can_include_explicit_attachments() {
    let dir = Fixture::new();
    let name = "task-conflicting-rows.txt";
    dir.write(name, "fixture");
    let capture = dir
        .root()
        .paste_with_files(&b"first\nsecond"[..], &[name])
        .unwrap();
    assert_eq!(capture.files()[name], "fixture");
    assert_eq!(capture.source(), None);
    assert!(matches!(
        dir.root().paste_with_files(&b"text"[..], &["sKiLL.md"]),
        Err(Error::Conflict)
    ));
}
