//! Opt-in qualification only. No application route accepts a worker or imports these results.
use crate::{
    identity::Digest,
    input::Root,
    pack::{Case, Pack, controls::Example},
    patch, runtime,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeSet,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Command, Stdio},
};

const IMAGE: &str = "sha256:7daf79ce858583aa9d034191ef659bb8389b0a6e0782515dd4e91604360de332";
const WIDTH: usize = 6;
const LIMIT: usize = 16 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    batch: String,
    image: String,
    outputs: Vec<String>,
}

fn observations(request: &[u8], count: usize, reader: &mut impl BufRead) -> Option<Vec<String>> {
    let mut bytes = Vec::new();
    reader
        .take((WIDTH * LIMIT * 6 + 1024) as u64)
        .read_until(b'\n', &mut bytes)
        .ok()?;
    let reply: Reply = serde_json::from_slice(&bytes).ok()?;
    (bytes.ends_with(b"\n")
        && reply.batch == Digest::document(request).to_string()
        && reply.image == IMAGE
        && reply.outputs.len() == count
        && reply.outputs.iter().all(|out| out.len() <= LIMIT))
    .then_some(reply.outputs)
}

// Use the same frozen patch and comparator for a control and a fresh recheck.
fn check_case(
    pack: &Pack,
    case: &Case,
    send: &mut impl Write,
    receive: &mut impl BufRead,
) -> (usize, Digest) {
    let recording = pack.recording(&case.id).unwrap();
    let path = case.starter.as_deref().unwrap();
    let name = path.rsplit('/').next().unwrap();
    let starter = pack.public_files(&case.id).unwrap()[path];
    let files = [(name.to_owned(), starter.to_owned())].into();
    let base = patch::manifest(&files).unwrap();
    let mut results = BTreeSet::new();
    let mut mistakes = BTreeSet::new();
    let mut receipts = vec![];
    let mut total = 0;
    for control in &recording.controls {
        let (patch, result, source) = match &control.patch {
            None => (None, base, starter.to_owned()),
            Some(asset) => {
                let bytes = pack.review_asset(asset).unwrap().as_bytes();
                let mut applied = patch::apply(&files, &[name], bytes).unwrap();
                assert_eq!(applied.starter, base);
                (
                    Some(applied.patch),
                    applied.result,
                    applied.files.remove(name).unwrap(),
                )
            }
        };
        assert!(results.insert(result));
        let mut missed = BTreeSet::new();
        let mut defect = false;
        let mut seen = vec![];
        for chunk in recording.examples.chunks(WIDTH) {
            let job =
                |ex: &Example| json!({"entry":recording.entry,"source":source,"input":ex.input});
            let mut line = serde_json::to_vec(&chunk.iter().map(job).collect::<Vec<_>>()).unwrap();
            line.push(b'\n');
            send.write_all(&line).unwrap();
            send.flush().unwrap();
            let outputs =
                observations(&line, chunk.len(), receive).expect("missing or invalid receipt");
            for (ex, raw) in chunk.iter().zip(outputs) {
                let matches = super::check_one(ex, |_| Some(raw.as_bytes().to_vec()))
                    .expect("invalid observation");
                // Independently check the simulated miss against the actual value.
                let miss = control.misses.iter().find(|m| m.example == ex.id);
                let context = || format!("{} {} {}", case.id, control.role, ex.id);
                assert_eq!(matches, miss.is_none(), "{}", context());
                if let Some(miss) = miss {
                    let observed: serde_json::Value = serde_json::from_str(&raw).unwrap();
                    assert!(
                        observed == miss.observed,
                        "unexpected miss in {}",
                        context()
                    );
                }
                seen.push((&ex.id, Digest::bytes(raw.as_bytes())));
                total += 1;
                if !matches {
                    missed.insert(&ex.check);
                    defect |= ex.category == "defect";
                }
            }
        }
        let valid = match control.role.as_str() {
            "starter" => defect,
            "reference" | "alternative" => missed.is_empty(),
            "mistake_a" | "mistake_b" => !missed.is_empty() && mistakes.insert(missed.clone()),
            _ => false,
        };
        assert!(valid, "{} {} missed {missed:?}", case.id, control.role);
        receipts.push(Digest::document(
            &serde_json::to_vec(&(
                "isolated-control/v1",
                pack.revision(),
                &case.id,
                &control.role,
                IMAGE,
                base,
                patch,
                result,
                seen,
                missed,
            ))
            .unwrap(),
        ));
    }
    assert_eq!((results.len(), mistakes.len()), (5, 2));
    (total, Digest::list(&receipts))
}

#[test]
#[ignore = "requires a trusted operator transport to the approved Linux worker"]
fn isolated_controls() {
    let root = Path::new("packs/cli-maintenance").canonicalize().unwrap();
    let pack = Pack::load(
        &Root::open(&root).unwrap(),
        Some(runtime::bundled_revision()),
    )
    .unwrap();
    let path = std::env::var_os("MDBENCH_TEST_WORKER").expect("operator transport required");
    assert!(Path::new(&path).is_absolute());
    let mut child = Command::new(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut send = child.stdin.take().unwrap();
    let mut receive = BufReader::new(child.stdout.take().unwrap());
    let mut total = 0;
    let mut receipts = vec![];
    for case in &pack.manifest().cases {
        let (count, receipt) = check_case(&pack, case, &mut send, &mut receive);
        eprintln!("{} {count} {receipt}", case.id);
        total += count;
        receipts.push(receipt);
        if case.id == "conflicting-rows" {
            assert_eq!(
                check_case(&pack, case, &mut send, &mut receive),
                (count, receipt)
            );
            eprintln!("Reverified {count} observations");
        }
    }
    drop(send);
    assert!(receive.fill_buf().unwrap().is_empty());
    assert!(child.wait().unwrap().success());
    assert_eq!((receipts.len(), total), (10, 570));
    eprintln!("Verified {total} observations {}", Digest::list(&receipts));
}

#[test]
fn incomplete_or_mismatched_receipts_block_comparison() {
    let request = b"approved batch\n";
    let hash = Digest::document(request).to_string();
    let reply = |batch: &str, image: &str, outputs: &[&str]| {
        format!(
            "{}\n",
            json!({"batch": batch, "image": image, "outputs": outputs})
        )
    };
    let ok = reply(&hash, IMAGE, &["42"]);
    let read = |s: &str| observations(request, 1, &mut s.as_bytes());
    assert_eq!(read(&ok).unwrap(), ["42"]);
    for bad in [
        String::new(),
        ok.trim_end().to_owned(),
        reply(&hash, "other", &["42"]),
        reply("other", IMAGE, &["42"]),
        reply(&hash, IMAGE, &[]),
        reply(&hash, IMAGE, &["42", "42"]),
        reply(&hash, IMAGE, &[&"x".repeat(LIMIT + 1)]),
    ] {
        assert!(read(&bad).is_none());
    }
}
