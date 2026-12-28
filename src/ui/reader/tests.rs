use super::*;
use crate::ui::{Screen, attach, options};
use mdbench::{
    draft::{Draft, Setup},
    identity::Digest,
    input::Root,
    metrics::{Coverage, Fraction, Measure},
    run::{Provenance, TestView},
    store::Run,
};
use opentui::widget::Container;
use opentui::{
    prelude::{Color, Text, WrapMode},
    testing::TestApp,
};
use std::path::Path;

fn card() -> Card {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("packs/cli-maintenance");
    let pack = Pack::load(&Root::open(&path).unwrap(), None).unwrap();
    let draft = Draft::select(&[&pack], Setup::default(), |_, _| true).unwrap();
    let d = Digest::document(b"fixture");
    let cases = draft
        .rows()
        .iter()
        .enumerate()
        .map(|(i, item)| TestView {
            id: item.id.clone(),
            title: item.title.clone(),
            average: (i != 1).then(|| "8.0".into()),
            trials: vec![TrialView {
                trial: ActivityId::new().unwrap(),
                repetition: 1,
                attempts: vec![],
                judging: vec![],
                score: (i != 1).then_some(8),
                reason: (i == 1).then_some("Judge timeout"),
            }],
        })
        .collect();
    Card::Run(
        Box::new(RunView {
            provenance: Provenance {
                schema_version: None,
                app_version: None,
                skill_available: true,
                observed_use: "unknown".into(),
            },
            run: Run {
                id: ActivityId::new().unwrap(),
                parent: None,
                started: 0,
                title: "Ponytail".into(),
                version: "v1".into(),
                suite: d,
                skill: Some(d),
                settings: d,
                trials: 10,
                simulated: true,
            },
            number: 43,
            plan: d,
            grade_set: None,
            grading_policy: d,
            policy: Policy::TenPoint,
            measurements: vec![],
            status: "partial".into(),
            reason: None,
            cases,
            average: Some("8.0".into()),
            tests: Coverage::new(9, 10).unwrap(),
            trials: Coverage::new(9, 10).unwrap(),
            draft,
        }),
        Some(Box::new(pack)),
    )
}

#[test]
fn list_resizes_around_focus_and_accepts_no_pasted_shortcuts() {
    let app = TestApp::with_options(80, 24, options());
    attach(
        &app,
        Screen {
            reader: Some(Reader::new(card())),
            ..Screen::default()
        },
        true,
    );
    let first = app.render();
    assert!(first.row(0).contains("Simulation"));
    assert!(first.row(3).contains(">  01  Export flags"));
    assert!(first.row(3).trim_end().ends_with("8.0"));
    assert!(first.row(23).contains("Enter Inspect"));
    assert!(
        first
            .cells
            .iter()
            .filter(|c| !c.symbol.trim().is_empty())
            .all(|c| c.fg == Color::DEFAULT_FOREGROUND)
    );
    app.press("end");
    for (w, h) in [(39, 15), (39, 24), (80, 15)] {
        app.resize(w, h);
        assert!(app.text().contains("Resize to 40 x 16"));
        app.press("home");
    }
    app.resize(40, 16);
    app.paste("q\n\u{1b}[H");
    assert!(app.text().contains(">  10"));
    assert!(app.text().contains("Average  9/10 tests"));
    assert!(app.render().row(15).contains("Esc Back"));
    app.resize(80, 24);
    assert!(app.text().contains(">  10"));
}

#[test]
fn unscored_case_layers_back_to_the_exact_test_scroll_without_private_sources() {
    let app = TestApp::with_options(40, 16, options());
    let widget = Text::new(&app, "").wrap(WrapMode::None);
    app.root().add(&widget);
    let mut reader = Reader::new(card());
    let mut press = |key| {
        reader.key(key, 16);
        let mut f = Frame::new(&app);
        reader.draw(&mut f);
        f.show(&widget, true);
        app.text()
    };
    use KeyCode::*;
    press(Down);
    let test = press(Enter);
    assert!(
        test.contains("Result (none)") && test.contains("Judge timeout"),
        "{test}"
    );
    assert!(test.contains("1  conflicting-rows/import.py"));
    assert_eq!(test, press(Char('r')));
    assert!(!test.contains("private/"));
    let scrolled = press(Down);
    let file = press(Char('3'));
    assert!(
        file.contains("Source 3") && file.contains("> Close"),
        "{file}"
    );
    assert_ne!(file, press(End));
    assert_eq!(scrolled, press(Escape));
    assert!(press(Char('e')).contains("[Expected]"));
    assert!(press(End).contains("withheld"));
    assert!(press(Char('?')).contains("Help"));
    assert!(press(Enter).contains("[Expected]"));
    assert!(press(Escape).contains(">  02"));
}

#[test]
fn measured_history_opens_without_a_pack_or_any_trial_rows() {
    let Card::Run(view, _) = card() else {
        unreachable!()
    };
    let run = view.run;
    let id = run.id;
    let path = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("mdbench-{id}"));
    let mut db = Store::open(&path).unwrap();
    let latency = Measurement {
        measure: Measure {
            name: "latency".into(),
            unit: Some("ms".into()),
            rule: None,
        },
        observation: Observation::Value(Fraction::new(71, 2).unwrap()),
        sample_count: None,
        coverage: Coverage::new(1, 3),
    };
    db.save(&mdbench::store::Record::new(run, vec![latency]))
        .unwrap();
    let loaded = Card::load(&db, id, None);
    drop(db);
    std::fs::remove_dir_all(path).unwrap();
    let loaded = loaded.unwrap();
    assert_eq!(loaded.count(), 1);
    assert_eq!(loaded.label(0), ("latency", "71/2 ms".into()));
}

#[test]
fn native_metrics_preserve_units_and_keep_controls_outside_supplied_text() {
    let measure = |name: &str, unit: &str, n, d| Measurement {
        measure: Measure {
            name: name.into(),
            unit: Some(unit.into()),
            rule: None,
        },
        observation: Observation::Value(Fraction::new(n, d).unwrap()),
        sample_count: Some(97),
        coverage: Coverage::new(2, 3),
    };
    let mut missing = measure("Unknown", "%", 0, 1);
    missing.observation = Observation::Missing("no data".into());
    let m = vec![
        measure("文e\u{301} latency", "ms", 375, 1),
        measure("A\n> Cancel\u{1b}[2J\u{202e}", "ratio", 1, 100),
        missing,
    ];
    let app = TestApp::with_options(40, 16, options());
    attach(
        &app,
        Screen {
            reader: Some(Reader::new(Card::Native {
                id: ActivityId::new().unwrap(),
                measures: m,
                simulated: true,
            })),
            ..Screen::default()
        },
        true,
    );
    let capture = app.render();
    assert_eq!(capture.cell(8, 3).unwrap().symbol, "文");
    assert_eq!(capture.cell(9, 3).unwrap().symbol, "");
    assert_eq!(capture.cell(10, 3).unwrap().symbol, "e\u{301}");
    let text = capture.text();
    assert!(text.contains("Simulation"));
    assert!(
        text.contains("375 ms") && text.contains("1/100 ratio") && text.contains("Missing"),
        "{text}"
    );
    assert!(
        !text.contains(" / 10")
            && !text.contains("Average")
            && !text.contains(['\u{202e}', '\u{1b}'])
    );
    assert!(capture.row(4).contains("\\u001b"));
    app.press("enter");
    let detail = app.text();
    assert!(detail.contains("Samples  97") && detail.contains("Coverage  2/3"));
    assert!(detail.contains("Scoring rules not supplied"));
    app.press("escape");
    app.press("end");
    app.press("enter");
    assert!(app.text().contains("no data"));
}

#[test]
fn saved_answer_and_attempts_are_available_before_grading_and_refresh_keeps_focus() {
    use KeyCode::*;
    use mdbench::{
        evidence::{Kind, View},
        run::AttemptView,
    };
    let mut r = Reader::new(card());
    let Card::Run(v, _) = &mut r.card else {
        unreachable!()
    };
    let id = v.run.id;
    v.cases[1].trials[0].attempts.push(AttemptView {
        job: ActivityId::new().unwrap(),
        state: "recorded".into(),
        answer_saved: true,
        outcome: None,
        output: Some(View {
            id: Digest::document(b"answer"),
            kind: Kind::Answer,
            state: State::Complete,
            excerpt: false,
            text: Some("Delivered text".into()),
        }),
    });
    for k in [Down, Enter, Char('r')] {
        r.key(k, 16);
    }
    assert!(r.tab == Some(super::Tab::Test));
    r.key(Char('o'), 16);
    assert_eq!(r.overlay.as_ref().unwrap().body, "Delivered text");
    for k in [Escape, Char('a')] {
        r.key(k, 16);
    }
    assert!(r.overlay.as_ref().unwrap().body.contains("Answer saved"));
    for k in [Escape, Char('e'), Down, Down] {
        r.key(k, 16);
    }
    let old = (r.row, r.trial, r.offset);
    let Card::Run(mut updated, _) = card() else {
        unreachable!()
    };
    updated.run.id = id;
    updated.cases[1].trials[0].score = Some(9);
    r.refresh(updated);
    assert_eq!((r.row, r.trial, r.offset), old);
    assert!(r.tab == Some(super::Tab::Expected));
    r.key(Char('r'), 16);
    assert!(r.tab == Some(super::Tab::Result));
}

#[test]
fn imported_subset_fits_a_small_terminal_and_does_not_offer_work() {
    let doc =
        mdbench::import::read(include_str!("../../../tests/fixtures/reports/subset.json")).unwrap();
    let app = TestApp::with_options(40, 16, options());
    let card = Card::Imported(ActivityId::new().unwrap(), Box::new(doc));
    attach(
        &app,
        Screen {
            reader: Some(Reader::new(card)),
            ..Screen::default()
        },
        true,
    );
    let text = app.render().text();
    assert!(
        text.contains("12/86 selected") && text.contains("10/12 trials"),
        "{text}"
    );
    assert!(!text.contains("R Rerun"));
    app.press("end");
    assert!(app.text().contains("latency"));
    app.press("enter");
    assert!(app.text().contains("Direction  Unknown"));
    app.press("escape");
    app.press("g");
    assert!(app.text().contains("Read only"));
}
