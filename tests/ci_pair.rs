//! Operator-only, two-host rehearsal. See docs/verification.md before running.
//! The supervisor exchanges the first line with the other trusted launcher.
//! The restricted job receives only its own plan ID and supplies the second frame.
#[allow(dead_code)]
#[path = "support/approved.rs"]
mod approved;
mod support;

use mdbench::{
    identity::{ActivityId, Digest},
    policy::{check_job_request, grant::Policy},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::io::{self, BufRead, Read, Write};
use std::{fs, path::Path};
use support::Home;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Peer {
    partition: Digest,
    grant: ActivityId,
}

fn counts(history: &Path) -> [i64; 4] {
    let db = rusqlite::Connection::open_with_flags(
        history.join("history.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    ["stage_grants", "requests", "stage_attempts", "history"].map(|table| {
        db.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    })
}

#[test]
#[ignore = "requires two independently supervised disposable hosts"]
fn independent_offline_allowances() {
    let h = Home::new();
    let proposal = h.json(
        &["plan", "--skill", "-", "--tests", "1"],
        "Preserve old flags.",
        0,
    );
    let id = proposal["ids"]["plan"].as_str().unwrap();
    h.json(&["review", id], "", 0);
    let grant = approved::grant(&h, id);
    let history = h.0.join("history");
    let path = history.join("operator/local.json");
    let original = fs::read(&path).unwrap();
    let mut policy: Policy = serde_json::from_slice(&original).unwrap();
    assert_eq!(policy.ceiling, 0);
    assert_eq!(policy.recipients, ["local"]);
    assert_eq!(counts(&history), [1, 0, 0, 0]);
    let local = Peer {
        partition: policy.partition,
        grant: grant.parse().unwrap(),
    };
    println!(
        "\nMDBENCH_PAIR {}",
        json!({"peer": local, "plan": id, "history": history})
    );
    io::stdout().flush().unwrap();

    let mut input = io::stdin().lock();
    let mut envelope = Vec::new();
    input
        .by_ref()
        .take(257)
        .read_until(b'\n', &mut envelope)
        .unwrap();
    assert!(envelope.len() <= 256 && envelope.ends_with(b"\n"));
    let remote: Peer = serde_json::from_slice(&envelope).unwrap();
    assert_ne!(remote.partition, local.partition);
    assert_ne!(remote.grant, local.grant);

    // Change exactly one field. A different user, plan or expiry cannot
    // account for the denial.
    policy.partition = remote.partition;
    fs::write(&path, serde_json::to_vec(&policy).unwrap()).unwrap();
    let denied = h
        .command()
        .current_dir(h.0.join("operator-work"))
        .args(["grant", "apply", "--file"])
        .arg(&path)
        .arg("--json")
        .output()
        .unwrap();
    fs::write(&path, original).unwrap();
    assert_eq!(denied.status.code(), Some(2));
    let error: serde_json::Value = serde_json::from_slice(&denied.stdout).unwrap();
    assert_eq!(error["errors"][0]["code"], "grant");
    let run = |g: &str, status| {
        h.json(
            &[
                "run",
                id,
                "--approve",
                id,
                "--grant",
                g,
                "--request",
                "operator-owned",
            ],
            "",
            status,
        )
    };
    let foreign = run(&remote.grant.to_string(), 2);
    assert_eq!(foreign["errors"][0]["code"], "authority");
    assert_eq!(counts(&history), [1, 0, 0, 0]);

    let mut frame = vec![];
    input.take(257).read_to_end(&mut frame).unwrap();
    check_job_request(&frame, policy.plan).unwrap();
    let first = run(&grant, 0);
    assert_eq!(first["data"]["simulated"], true);
    assert_eq!(first["ids"], run(&grant, 0)["ids"]);
    assert_eq!(counts(&history), [1, 1, 1, 1]);
    drop(h);
    assert!(!history.exists());
}
