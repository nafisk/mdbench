//! The sandboxed client sees only the gateway. The separate mock provider
//! records what the Rust transport actually allowed across the boundary.
use mdbench::{
    identity::{ActivityId, Digest},
    policy::Settings,
    runtime::codex::{
        Block, Input, Review,
        transport::{ENDPOINT, Instructions, Launch, Transport},
    },
};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
};

fn receive(reader: &mut impl BufRead) -> Value {
    let mut line = String::new();
    reader.take(1024 * 1024).read_line(&mut line).unwrap();
    assert!(line.ends_with('\n'), "missing or oversized mock frame");
    serde_json::from_str(&line).unwrap()
}

fn run(case: &str, expected: Option<Block>) {
    let client = std::env::var_os("MDBENCH_TEST_CODEX").expect("set the native client path");
    let python = std::env::var_os("MDBENCH_TEST_PYTHON").expect("set the Python 3.11+ path");
    assert!(std::path::Path::new(&python).is_absolute());
    let mut worker = Command::new(python)
        .args(["-EsB", "tests/codex_guarded.py", "--client"])
        .arg(client)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut send = worker.stdin.take().unwrap();
    let mut recv = BufReader::new(worker.stdout.take().unwrap());
    writeln!(send, "{case}").unwrap();
    let input = receive(&mut recv);
    let launch = Launch {
        root: input["root"].as_str().unwrap(),
        utc_date: input["date"].as_str().unwrap(),
    };
    let raw = input["request"].as_str().unwrap().as_bytes();
    let mut stage = Settings::default().execution;
    stage.agent = "codex-offline".into();
    stage.recipient = ENDPOINT.into();
    stage.model = "fixture-2026-04-01".into();
    let instructions = Instructions {
        common: "MDBENCH_COMMON",
        developer: "USE_ONLY_SYNTHETIC_DATA",
        skill: (case == "skill").then_some("REVIEWED_SKILL"),
    };
    let review = Review {
        attempt: ActivityId::new().unwrap(),
        stage: &stage,
        revision: &stage.model,
        common: instructions.common_digest(),
        skill: instructions.skill.map(Digest::text),
        input: Input::Execute {
            assignment: "SYNTHETIC_PROMPT",
        },
        reserved: 0,
    };
    let scope = review.scope().unwrap();
    let lease = Cell::new((case != "revoked").then_some(scope));
    let gate = Transport::new(&review, instructions).unwrap();
    let result = gate.exchange(
        launch,
        raw,
        || lease.get(),
        |destination, wire| {
            assert_eq!(destination, ENDPOINT);
            writeln!(
                send,
                "{}",
                json!({"post":std::str::from_utf8(wire).unwrap()})
            )
            .unwrap();
            let reply = receive(&mut recv);
            if case == "late-revocation" {
                lease.set(None);
            }
            Ok((
                reply["status"].as_u64().unwrap().try_into().unwrap(),
                reply["body"].as_str().unwrap().as_bytes().to_vec(),
            ))
        },
    );
    match &result {
        Ok(receipt) => {
            assert_eq!(receipt.attempt, review.attempt);
            assert_eq!(receipt.scope, scope);
            assert_eq!(receipt.model, stage.model);
            assert_eq!(receipt.usage.total_tokens, 19);
            serde_json::to_writer(&mut send, receipt).unwrap();
        }
        Err(_) => write!(send, "{}", json!({"blocked":true})).unwrap(),
    }
    writeln!(send).unwrap();
    drop(send);
    assert!(worker.wait().unwrap().success(), "{case}");
    assert_eq!(result.err(), expected, "{case}");
    eprintln!("{case} checked");
}

#[test]
#[ignore = "requires an approved, pinned macOS Codex client and loopback mock"]
fn guarded_packaged_client() {
    for (case, reason) in [
        ("baseline", None),
        ("skill", None),
        ("ambient", Some(Block::Client)),
        ("prompt-change", Some(Block::Client)),
        ("retry", Some(Block::Client)),
        ("redirect", Some(Block::Client)),
        ("model-change", Some(Block::Model)),
        ("bad-schema", Some(Block::Schema)),
        ("tool", Some(Block::Client)),
        ("partial", Some(Block::Sequence)),
        ("over-limit", Some(Block::Budget)),
        ("revoked", Some(Block::Authority)),
        ("late-revocation", Some(Block::Authority)),
    ] {
        run(case, reason);
    }
}
