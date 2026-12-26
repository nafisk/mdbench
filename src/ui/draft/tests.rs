use super::*;
use mdbench::input::{Root, Snapshot};
use opentui::{input::KeyCode::*, testing::TestApp};
use std::path::Path;

fn example(n: usize) -> Review {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/cli-maintenance");
    let pack = Pack::load(&Root::open(&dir).unwrap(), None).unwrap();
    let settings = draft::Setup {
        count: n,
        ..Default::default()
    };
    let available = &pack.manifest().cases[..n];
    let draft = Draft::select(&[&pack], settings, |_, case| {
        available.iter().any(|c| c.id == case.id)
    })
    .unwrap();
    Review::new(
        draft,
        pack,
        Skill::Reviewed(Snapshot::paste("Sample".as_bytes()).unwrap()),
    )
}

fn press(review: &mut Review, keys: &[KeyCode]) {
    let app = TestApp::with_options(40, 16, crate::ui::options());
    for &key in keys {
        review.draw(&mut Frame::new(&app));
        assert!(matches!(review.key(key, 16).unwrap(), Action::Stay));
    }
}

#[test]
fn workload_changes_preserve_edits_and_shrinking_defaults_to_cancel() {
    let mut r = example(10);
    assert_eq!(r.preview(), "10 × 1 × 1 = 10 trials");
    press(&mut r, &[End, Char('e')]);
    r.put(" StrictMode");
    press(&mut r, &[Tab, Tab, Tab, Tab, Tab, Enter, Char('c')]);
    assert_eq!(r.preview(), "10 × 2 × 1 = 20 trials");
    press(
        &mut r,
        &[
            Char('s'),
            Char('t'),
            Backspace,
            Char('3'),
            Enter,
            Char('s'),
            Char('w'),
            Backspace,
            Backspace,
            Backspace,
            Backspace,
            Char('2'),
            Enter,
        ],
    );
    assert_eq!(r.preview(), "10 × 2 × 3 = 60 trials");
    assert_eq!(r.draft.setup().workers.unwrap().get(), 2);
    press(&mut r, &[Char('c'), Char('-'), Enter]);
    assert_eq!(r.draft.setup().conditions, Conditions::WithoutSkill);
    assert_eq!(r.row, 9);
    assert!(
        r.draft.rows()[9]
            .custom
            .as_ref()
            .unwrap()
            .assignment
            .contains("StrictMode")
    );
    press(&mut r, &[Char('r')]);
    assert!(r.plan.is_none());
    assert!(r.dialog.as_ref().unwrap().body.contains("fresh validation"));
    press(&mut r, &[Escape, Char('-'), Tab, Enter]);
    assert_eq!(r.row, 8);
    assert_eq!(r.draft.rows().len(), 9);
}

#[test]
fn preview_respects_the_pack_limit_and_shows_changed_recipients() {
    let mut r = example(8);
    press(&mut r, &[Down, Char('+')]);
    assert!(r.dialog.as_ref().unwrap().body.contains("Only 8"));
    assert_eq!(r.draft.rows().len(), 8);
    assert_eq!(r.row, 1);
    r.settings.execution.recipient = "unsupported".into();
    assert!(r.details().contains("unsupported"));
    press(&mut r, &[Escape, Char('s'), Escape]);
    assert!(r.plan.is_none());
    assert_eq!(r.row, 1);
}
