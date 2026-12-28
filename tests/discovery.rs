use std::io::Write;
use std::process::{Command, Stdio};

fn invoke(args: &[&str]) -> (i32, serde_json::Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mdbench"))
        .env_clear()
        .env("CI", "true")
        .args(["discover", "--skill", "-"])
        .args(args)
        .arg("--json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child
        .stdin
        .take()
        .unwrap()
        .write_all(b"Prefer plain language. PRIVATE_MARKER");
    let out = child.wait_with_output().unwrap();
    assert!(!String::from_utf8_lossy(&out.stdout).contains("PRIVATE_MARKER"));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("PRIVATE_MARKER"));
    (
        out.status.code().unwrap(),
        serde_json::from_slice(&out.stdout).unwrap(),
    )
}

#[test]
fn preview_is_local_and_restricted_jobs_cannot_start_the_model() {
    let (exit, r) = invoke(&[]);
    assert_eq!(exit, 0);
    assert_eq!(r["data"]["dispatched"], false);
    assert!(r["ids"].get("approval").is_none());
    let (_, follow_up) = invoke(&["--after", "1234567890abcdef1234567890abcdef"]);
    assert_eq!(follow_up["errors"][0]["code"], "restricted_job");
    assert_eq!(r["data"]["requested"], 10);
    assert_eq!(r["data"]["max_requests"], 25);
    assert_eq!(invoke(&["--tests", "3"]).1["data"]["max_requests"], 11);
    assert_eq!(
        invoke(&["--on-device"]).1["errors"][0]["code"],
        "restricted_job"
    );
    for bad in [
        &["--tests", "0"][..],
        &["--tests", "13"],
        &["--on-device", "--on-device"],
        &["--after", "bad"],
    ] {
        assert_eq!(invoke(bad).0, 2)
    }
}
