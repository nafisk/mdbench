use mdbench::{
    draft::{Conditions, Custom, Draft, Error, Label, Setup, count},
    identity::ActivityId,
    input::Root,
    pack::{Pack, Track},
};
use serde_json::{Value, json};
use std::{fs, num::NonZeroUsize, os::unix::fs::DirBuilderExt, path::Path};

fn fixture(name: &str, n: usize, whole: bool) -> Pack {
    let base = Path::new("tests/fixtures/packs/mini");
    let dir = std::env::temp_dir()
        .canonicalize()
        .unwrap()
        .join(format!("mdbench-{}", ActivityId::new().unwrap()));
    fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
    let mut m: Value =
        serde_json::from_str(&fs::read_to_string(base.join("pack.json")).unwrap()).unwrap();
    for asset in m["assets"].as_array().unwrap() {
        let file = asset["path"].as_str().unwrap();
        fs::copy(base.join(file), dir.join(file)).unwrap();
    }
    m["source"] = json!(name);
    let mut ids = vec![];
    let cases: Vec<_> = (0..n)
        .map(|i| {
            let mut case = m["cases"][usize::from(i == 1)].clone();
            let id = format!("row-{i}");
            case["id"] = json!(id);
            case["behavior"] = json!(format!("{name}-{i}"));
            ids.push(id);
            case
        })
        .collect();
    m["cases"] = json!(cases);
    if whole {
        m["splits"] = json!([{"name":"locked","members":ids,"minimum":1,"indivisible":true}]);
    }
    fs::write(dir.join("pack.json"), m.to_string()).unwrap();
    let pack = Pack::load(&Root::open(&dir).unwrap(), None).unwrap();
    fs::remove_dir_all(dir).unwrap();
    pack
}

fn custom() -> Custom {
    Custom {
        assignment: "Handle empty input".into(),
        setup: "An empty batch".into(),
        expected: None,
        checks: vec![],
        improvements: vec![],
    }
}
fn select(source: &Pack, setup: Setup) -> Draft {
    Draft::select(&[source], setup, |_, _| true).unwrap()
}

#[test]
fn resize_preserves_edited_rows_and_capacity() {
    let pack = fixture("large", 13, false);
    let setup = Setup {
        workers: NonZeroUsize::new(2),
        ..Setup::default()
    };
    let mut d = select(&pack, setup);
    assert_eq!(d.rows().len(), 10);
    assert_eq!(d.setup().trials.get(), 1);
    assert_eq!(d.setup().conditions, Conditions::Skill);
    assert_eq!(d.label(), Label::Subset);
    d.edit("row-3", custom()).unwrap();
    let first = d.rows()[..8].to_vec();
    d.resize(8, &[]).unwrap();
    d.resize(13, &[]).unwrap();
    assert_eq!(d.rows()[..8], first);
    assert_eq!(d.rows().len(), 13);
    assert_eq!(d.setup().workers.unwrap().get(), 2);
    assert_eq!(d.label(), Label::Modified);
    assert_eq!(d.revision(), 4);
    assert!(d.rows()[3].custom.as_ref().unwrap().checks.is_empty());
    assert_eq!(d.source().track, Track::Challenge);
    assert_eq!(d.source().revision, pack.revision());
    let prior = d.clone();
    assert_eq!(
        d.resize(3, &[]),
        Err(Error::ConfirmRemoval(vec!["row-3".into()]))
    );
    assert_eq!(d.resize(14, &[]), Err(Error::Available(13)));
    assert_eq!(d.resize(0, &[]), Err(Error::InvalidCount));
    assert_eq!(prior, d);
    d.resize(3, &["row-3"]).unwrap();
    assert_eq!(d.rows().len(), 3);
}

#[test]
fn counts_are_positive_and_sources_never_silently_change() {
    for text in [
        "0",
        "",
        "-1",
        "1.0",
        "12x",
        " 2",
        "999999999999999999999999999999",
    ] {
        assert_eq!(count(text), Err(Error::InvalidCount));
    }
    assert_eq!(count("13"), Ok(13));
    let small = fixture("small", 8, false);
    let large = fixture("large", 13, false);
    let request = Setup {
        source: Some("small".into()),
        ..Setup::default()
    };
    assert_eq!(
        Draft::select(&[&small, &large], request, |_, _| true),
        Err(Error::Available(8))
    );
    let mut d = select(
        &small,
        Setup {
            count: 8,
            ..Setup::default()
        },
    );
    assert_eq!(d.label(), Label::Full);
    assert_eq!(d.resize(9, &[]), Err(Error::Available(8)));
    let capped = Setup {
        limit: 3,
        ..Setup::default()
    };
    assert_eq!(
        Draft::select(&[&large], capped, |_, _| true),
        Err(Error::Available(3))
    );
    assert_eq!(
        Draft::select(&[&small, &large], Setup::default(), |_, _| false),
        Err(Error::OfferGeneration)
    );
}

#[test]
fn a_whole_split_cannot_be_trimmed_or_filled_from_another_source() {
    let locked = fixture("fixed", 8, true);
    assert_eq!(
        Draft::select(&[&locked], Setup::default(), |_, _| true),
        Err(Error::WholeSplit(8))
    );
    let mut draft = select(
        &locked,
        Setup {
            count: 8,
            ..Setup::default()
        },
    );
    assert_eq!(draft.setup().split.as_deref(), Some("locked"));
    assert_eq!(draft.remove("row-1"), Err(Error::WholeSplit(8)));
    assert_eq!(draft.add("another", custom()), Err(Error::WholeSplit(8)));
    let bad = Setup {
        count: 8,
        split: Some("other".into()),
        ..Setup::default()
    };
    assert_eq!(
        Draft::select(&[&locked], bad, |_, _| true),
        Err(Error::ChooseSplit)
    );
}

#[test]
fn eligible_behavior_coverage_and_seed_determine_auto_selection() {
    let a = fixture("a", 13, false);
    let b = fixture("b", 13, false);
    let mut setup = Setup::default();
    setup.behaviors.insert("b-11".into());
    let choose = |packs: &[&Pack], seed| {
        Draft::select(
            packs,
            Setup {
                seed: Some(seed),
                ..setup.clone()
            },
            |_, case| case.id != "row-2",
        )
        .unwrap()
    };
    let d = choose(&[&a, &b], 9);
    assert_eq!(d, choose(&[&b, &a], 9));
    assert_eq!(d.source().name, "b");
    for (draft, order) in [
        (d, [11, 10, 12, 1, 7, 8, 3, 6, 9, 4]),
        (choose(&[&a, &b], 10), [11, 12, 4, 3, 0, 1, 10, 5, 7, 6]),
    ] {
        let ids: Vec<_> = draft.rows().iter().map(|r| &r.id).collect();
        assert_eq!(ids, order.map(|i| format!("row-{i}")).each_ref());
    }
}

#[test]
fn edits_are_atomic_and_link_to_the_source() {
    let source = fixture("a", 13, false);
    let mut d = select(&source, Setup::default());
    let keep = d.rows()[1].clone();
    d.replace("row-0", "row-11").unwrap();
    assert_eq!(d.rows()[1], keep);
    d.add("mine", custom()).unwrap();
    assert_eq!(d.rows().last().unwrap().origin, None);
    let prior = d.clone();
    assert_eq!(d.add("mine", custom()), Err(Error::Duplicate));
    assert_eq!(d.replace("mine", "row-1"), Err(Error::Duplicate));
    let mut bad = custom();
    bad.setup = "API_KEY=synthetic-test-value".into();
    assert_eq!(d.edit("row-1", bad), Err(Error::InvalidEdit));
    assert_eq!(prior, d);
    d.remove("mine").unwrap();
    d.edit("row-1", custom()).unwrap();
    assert_eq!(d.rows()[1].origin, source.case_revision("row-1"));
    assert_eq!(d.label(), Label::Modified);
}

#[test]
fn a_pinned_release_never_falls_back_and_filtered_ids_remain_reserved() {
    let old = fixture("local", 13, false);
    let newer = fixture("local", 14, false);
    let request = Setup {
        source: Some("local".into()),
        pin: Some(old.revision()),
        ..Setup::default()
    };
    assert_eq!(
        Draft::select(&[&newer], request.clone(), |_, _| true),
        Err(Error::UnknownSource)
    );
    let mut draft = Draft::select(&[&newer, &old], request, |_, c| c.id != "row-0").unwrap();
    assert_eq!(draft.source().revision, old.revision());
    assert_eq!(draft.add("row-0", custom()), Err(Error::Duplicate));
}
