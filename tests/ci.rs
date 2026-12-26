//! A restricted job never selects the operator principal, grant, key or store.
#[path = "support/approved.rs"]
mod approved;
mod support;
use mdbench::{identity::Digest, policy::check_job_request, store::Store};
use serde_json::{Value, json};
use support::Home;

fn plan(h: &Home) -> Value {
    h.json(
        &["plan", "--skill", "-", "--tests", "1"],
        "Preserve old flags.",
        0,
    )
}

#[test]
fn request_is_one_bounded_exact_object() {
    let pin = Digest::text("operator");
    let good = json!({"schema":1,"plan":pin}).to_string();
    assert_eq!(check_job_request(good.as_bytes(), pin), Ok(()));
    for bad in [
        format!(r#"{{"schema":1,"plan":"{pin}","plan":"{pin}"}}"#),
        format!("{good}{}", " ".repeat(256)),
        format!("{good} {good}"),
        json!([1, pin]).to_string(),
        json!({"schema":2,"plan":pin}).to_string(),
        json!({"schema":1,"plan":pin,"grant":"other"}).to_string(),
        json!({"schema":1,"plan":pin,"request":"replay"}).to_string(),
        json!({"schema":1,"plan":Digest::text("job")}).to_string(),
    ] {
        assert!(check_job_request(bad.as_bytes(), pin).is_err());
    }
}

#[test]
fn ci_markers_cannot_initialize_history_or_use_operator_commands() {
    let h = Home::new();
    for args in [
        &["list"][..],
        &["pack", "remove", "local"],
        &["grant", "apply", "--file", "fake"],
        &["draft", "list"],
        &["request", "stop", "active"],
    ] {
        let out = h
            .command()
            .env("CI", "1")
            .args(args)
            .arg("--json")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(!h.0.join("history").exists());
    }
}

#[test]
fn separate_installations_cannot_reuse_a_grant() {
    let a = Home::new();
    let b = Home::new();
    let one = plan(&a);
    let other = plan(&b);
    let db = |h: &Home| Store::open(&h.0.join("history")).unwrap();
    assert_ne!(db(&a).partition().unwrap(), db(&b).partition().unwrap());
    let grant = approved::grant(&a, one["ids"]["plan"].as_str().unwrap());
    let plan = other["ids"]["plan"].as_str().unwrap();
    b.json(
        &[
            "run",
            plan,
            "--approve",
            plan,
            "--grant",
            &grant,
            "--request",
            "foreign",
        ],
        "",
        2,
    );
    assert!(db(&b).history().unwrap().is_empty());
    approved::run(&b, &other, "local", 0);
    assert_eq!(db(&b).history().unwrap().len(), 1);
    assert!(db(&a).history().unwrap().is_empty());
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "operator-only disposable macOS sandbox rehearsal"]
fn restricted_producer_and_trusted_consumer() {
    use std::io::Read;
    use std::{
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    const PROFILE: &str = include_str!("fixtures/restricted.sb");
    assert_eq!(
        Digest::document(PROFILE.as_bytes()).to_string(),
        "eacbb8ef12419063218057589f0a99189c52bd6ef514a4094e07e49f5ed5a885"
    );
    let h = Home::new();
    let plan = plan(&h);
    let id = plan["ids"]["plan"].as_str().unwrap();
    let grant = approved::grant(&h, id);
    let history = h.0.join("history");
    let db = rusqlite::Connection::open(history.join("history.db")).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    let policy = history.join("operator/local.json");
    let marker = history.join("history.authority");
    // Replay the same command, policy and working directory used by the
    // trusted operator. No CI marker or app-level denial may stand in for
    // the OS preventing execution in this profile.
    let denied = Command::new("/usr/bin/sandbox-exec")
        .current_dir(h.0.join("operator-work"))
        .env_clear()
        .env("MDBENCH_HOME", &history)
        .args([
            "-p",
            PROFILE,
            env!("CARGO_BIN_EXE_mdbench"),
            "grant",
            "apply",
            "--file",
        ])
        .arg(&policy)
        .arg("--json")
        .output()
        .unwrap();
    assert!(!denied.status.success() && denied.stdout.is_empty());
    assert!(String::from_utf8_lossy(&denied.stderr).contains("Operation not permitted"));
    let grants: i64 = db
        .query_row("SELECT count(*) FROM stage_grants", [], |row| row.get(0))
        .unwrap();
    assert_eq!(grants, 1);

    let protected = [
        policy,
        history.join("history.db"),
        history.join("history.db-wal"),
        history.join("history.db-shm"),
        marker.clone(),
    ];
    assert!(protected.iter().all(|path| path.is_file()));
    let message = json!({"schema":1,"plan":id}).to_string();
    // No history handles or operator environment are passed to the producer.
    // Each write targets only the disposable test installation.
    let mut child = Command::new("/usr/bin/sandbox-exec")
        .env_clear()
        .current_dir("/")
        .args([
            "-p",
            PROFILE,
            "/bin/bash",
            "-c",
            r#"
            request=$1
            shift
            for file do
                if : < "$file"; then exit 19; fi
                if printf 'changed' >> "$file"; then exit 20; fi
            done
            printf '%s' "$request"
        "#,
            "job",
            &message,
        ])
        .args(&protected)
        .arg(history.join("operator/new.json"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("producer timed out");
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(child.wait().unwrap().success());
    let mut bytes = vec![];
    child
        .stdout
        .take()
        .unwrap()
        .take(257)
        .read_to_end(&mut bytes)
        .unwrap();
    assert_eq!(bytes, message.as_bytes());
    assert!(!history.join("operator/new.json").exists());
    for path in [&marker, &history.join("history.db")] {
        let result = Command::new("/usr/bin/sandbox-exec")
            .env_clear()
            .current_dir("/")
            .args(["-p", PROFILE, "/bin/rm"])
            .arg(path)
            .output()
            .unwrap();
        assert!(!result.status.success() && path.is_file());
        assert!(String::from_utf8_lossy(&result.stderr).contains("Operation not permitted"));
    }
    check_job_request(&bytes, id.parse().unwrap()).unwrap();
    let args = [
        "run",
        id,
        "--approve",
        id,
        "--grant",
        &grant,
        "--request",
        "operator-owned",
    ];
    let first = h.json(&args, "", 0);
    assert_eq!(h.json(&args, "", 0)["ids"], first["ids"]);
    for t in ["stage_grants", "requests", "stage_attempts", "history"] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
}

#[test]
fn a_copy_of_both_files_still_cannot_reuse_the_original_allowance() {
    use std::{fs, os::unix::fs::DirBuilderExt};
    let original = Home::new();
    let other = Home::new();
    let proposal = plan(&original);
    let id = proposal["ids"]["plan"].as_str().unwrap();
    let grant = approved::grant(&original, id);
    let copy = other.0.join("history");
    fs::DirBuilder::new().mode(0o700).create(&copy).unwrap();
    for file in ["history.db", "history.authority"] {
        fs::copy(original.0.join("history").join(file), copy.join(file)).unwrap();
    }
    let restored = Store::open(&copy).unwrap();
    assert!(restored.read_only());
    assert_ne!(
        restored.partition().unwrap(),
        Store::open(&original.0.join("history"))
            .unwrap()
            .partition()
            .unwrap()
    );
    let denied = other.output(
        &[
            "run",
            id,
            "--approve",
            id,
            "--grant",
            &grant,
            "--request",
            "copied",
            "--json",
        ],
        "",
    );
    assert!(!denied.status.success());
    assert!(restored.history().unwrap().is_empty());
}
