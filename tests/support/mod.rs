use mdbench::identity::ActivityId;
use serde_json::Value;
use std::{
    fs,
    io::Write,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    process::{Command, Output, Stdio},
};
pub struct Home(pub PathBuf);
impl Home {
    pub fn new() -> Self {
        let path = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("mdbench-{}", ActivityId::new().unwrap()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }
    pub fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_mdbench"));
        cmd.current_dir(&self.0)
            .env_clear()
            .env("MDBENCH_HOME", self.0.join("history"))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::piped());
        cmd
    }
    pub fn output(&self, args: &[&str], stdin: &str) -> Output {
        let mut child = self.command().args(args).spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }
    pub fn json(&self, args: &[&str], stdin: &str, status: i32) -> Value {
        let output = self.output(&[args, &["--json"]].concat(), stdin);
        assert_eq!(
            output.status.code(),
            Some(status),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        for data in [&output.stdout, &output.stderr] {
            let text = std::str::from_utf8(data).unwrap();
            assert!(!text.contains(['\x1b', '\r', '\u{202e}']));
            assert!(
                !text.contains("hidden-marker")
                    && !text.contains("private/")
                    && !text.contains("synthetic-token")
            );
        }
        assert_eq!(output.stderr.is_empty(), status == 0);
        assert_eq!(output.stdout.iter().filter(|v| **v == b'\n').count(), 1);
        let value: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(value["version"], 1);
        assert_eq!(value["errors"].as_array().unwrap().is_empty(), status == 0);
        assert!(value["ids"].is_object() && value["warnings"].is_array());
        value
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
