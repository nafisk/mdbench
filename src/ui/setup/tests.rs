use super::*;
use crate::ui::{Screen, attach, options};
use opentui::{input::KeyCode::*, testing::TestApp};
use std::{env, fs, os::unix::fs::symlink, path::PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let path = env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", ActivityId::new().unwrap()));
        fs::create_dir_all(path.join("skills/pony")).unwrap();
        fs::write(path.join("skills/pony/SKILL.md"), "Original").unwrap();
        fs::write(path.join("skills/other.md"), "Other").unwrap();
        fs::write(path.join("skills/.env.md"), "Forbidden").unwrap();
        symlink("pony", path.join("skills/link")).unwrap();
        Self(path)
    }

    fn paths(&self) -> Paths {
        Paths {
            base: self.0.join("skills"),
            home: Some(self.0.clone()),
            confined: true,
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn completion_obeys_the_root_and_selects_frozen_bytes() {
    let folder = Folder::new();
    let paths = folder.paths();
    assert_eq!(paths.complete("").unwrap(), vec!["other.md", "pony/"]);
    assert_eq!(paths.complete("pony/S").unwrap(), vec!["pony/SKILL.md"]);
    assert!(paths.complete("link/").is_err());
    assert!(paths.capture("link/SKILL.md").is_err());
    assert!(paths.capture("../other.md").is_err());
    assert!(paths.complete("~/").is_err());
    assert!(paths.capture("~/.env.md").is_err());
    fs::create_dir(folder.0.join("skills-else")).unwrap();
    assert!(paths.complete("~/skills-else/").is_err());
    let mut chooser = Setup::new(paths, None, None);
    for key in [Enter, Backspace, Tab, Down, Enter] {
        chooser.key(key, 16);
    }
    assert_eq!(chooser.path.text, "pony/");
    assert!(chooser.focus == Focus::Review);
    fs::write(folder.0.join("skills/pony/SKILL.md"), "Replacement").unwrap();
    chooser.key(Char('i'), 16);
    assert!(chooser.dialog.as_ref().unwrap().body.contains("Original"));
    assert!(
        !chooser
            .dialog
            .as_ref()
            .unwrap()
            .body
            .contains("Replacement")
    );
    chooser.key(Escape, 16);
    for (path, text) in [("empty.md", " "), ("new.md", "")] {
        fs::write(folder.0.join("skills").join(path), text).unwrap();
    }
    for path in ["empty.md", "missing.md", ".env.md"] {
        if chooser.focus == Focus::Review {
            chooser.key(Tab, 16);
        }
        chooser.key(Enter, 16);
        chooser.put(path);
        chooser.key(Enter, 16);
        assert_eq!(chooser.path.text, path);
        assert!(chooser.error.is_some());
        assert_eq!(chooser.snapshot.as_ref().unwrap().markdown(), "Original");
    }
    chooser.key(Char('b'), 16);
    chooser.put("New skill\nSecond line");
    chooser.key(Tab, 16);
    chooser.key(Enter, 16);
    assert_eq!(
        chooser.snapshot.unwrap().markdown(),
        "New skill\nSecond line"
    );
}

#[test]
fn new_version_cancel_and_acknowledgment_use_the_exact_reviewed_bytes() {
    let folder = Folder::new();
    let paths = Paths {
        home: Some(folder.0.clone()),
        base: folder.0.join("skills-else"),
        confined: false,
    };
    let parent = Parent {
        id: ActivityId::new().unwrap(),
        number: 41,
        name: Some("Previous".into()),
        supplied: true,
    };
    let mut chooser = Setup::new(paths, Some("~/skills/pony".into()), Some(parent));
    let app = TestApp::with_options(40, 16, options());
    chooser.draw(&mut Frame::new(&app));
    chooser.key(Enter, 16);
    assert!(chooser.snapshot.is_none());
    chooser.key(Enter, 16);
    chooser.key(Enter, 16);
    chooser.draw(&mut Frame::new(&app));
    fs::write(folder.0.join("skills/pony/SKILL.md"), "changed").unwrap();
    chooser.key(Tab, 16);
    chooser.key(Enter, 16);
    assert_eq!(chooser.snapshot.unwrap().markdown(), "Original");
}

#[test]
fn paste_preserves_shortcuts_text_and_cursor_across_vim_and_resize() {
    let app = TestApp::with_options(40, 16, options());
    attach(
        &app,
        Screen {
            choosing: true,
            ..Screen::default()
        },
        true,
    );
    app.press("b");
    app.paste("R ? q V\nAB");
    app.press("left");
    app.press("f2");
    app.paste("ignore this");
    assert!(app.text().contains("Vim Normal"));
    app.press("i");
    app.press("shift+x");
    app.press("escape");
    assert!(app.text().contains("Vim Normal"));
    app.press("escape");
    app.press("b");
    app.press("f2");
    app.resize(39, 15);
    app.paste("invisible");
    app.resize(40, 16);
    app.press("tab");
    assert!(app.text().contains(">  Use text"));
    app.press("enter");
    app.press("i");
    let text = app.text();
    assert!(
        text.contains("Reviewed skill") && text.contains("R ? q V") && text.contains("AXB"),
        "{text}"
    );
    assert!(!text.contains("ignore") && !text.contains("invisible") && !app.is_quitting());
}

#[test]
fn pasted_escape_sequences_are_text_and_cannot_be_accepted_as_a_skill() {
    let mut s = Setup::default();
    s.key(Char('b'), 16);
    s.put("\u{1b}[A\nr\nq");
    assert_eq!(s.paste.text, "\u{1b}[A\nr\nq");
    s.key(Tab, 16);
    s.key(Enter, 16);
    assert!(s.snapshot.is_none() && s.error.is_some() && s.editing());
    assert!(s.paste.text.contains("[A"));
}

#[test]
fn vim_edits_move_by_grapheme() {
    let mut e = Editor::default();
    e.insert("AB\n文e\u{301}!");
    e.toggle();
    for c in "hhxka".chars() {
        e.key(Char(c));
    }
    e.key(Char('X'));
    assert_eq!(e.text, "ABX\n文!");
    let cursor = e.cursor;
    e.toggle();
    assert_eq!(cursor, e.cursor);
}

#[test]
fn model_test_counts_are_bounded_without_limiting_recorded_packs() {
    for choice in [
        discovery::Choice::Both,
        discovery::Choice::Apple,
        discovery::Choice::Neon,
    ] {
        let mut setup = Setup {
            saved: Some(choice),
            ..Setup::default()
        };
        setup.config.count = discovery::MAX_TESTS;
        setup.key(Char('+'), 24);
        assert_eq!(setup.config.count, discovery::MAX_TESTS);
        setup.once = Some(discovery::Choice::Recorded);
        setup.key(Char('+'), 24);
        assert_eq!(setup.config.count, discovery::MAX_TESTS + 1);
        setup.once = None;
        setup.config.source = Some(cli::BUILTIN.into());
        setup.key(Char('+'), 24);
        assert_eq!(setup.config.count, discovery::MAX_TESTS + 2);
    }
}
