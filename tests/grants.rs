mod support;
use mdbench::{
    identity::ActivityId,
    policy::ledger::{Phase, Request},
    store::Store,
};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::PathBuf,
    process::Command,
};
use support::Home;

struct Fixture {
    home: Home,
    plan: String,
    policy: Value,
    path: PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let home = Home::new();
        let project = home.0.join("project");
        fs::create_dir(&project).unwrap();
        fs::write(project.join("SKILL.md"), "approved instruction").unwrap();
        let result = home
            .command()
            .current_dir(&project)
            .args(["plan", "--skill", ".", "--json"])
            .output()
            .unwrap();
        assert!(result.status.success());
        let plan = serde_json::from_slice::<Value>(&result.stdout).unwrap()["ids"]["plan"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut policy = home.json(&["grant", "template", &plan], "", 0)["data"]["policy"].clone();
        assert_eq!(policy["expires"], 0);
        assert_eq!(policy["input_roots"].as_array().unwrap().len(), 1);
        policy["expires"] = json!(4102444800_i64);
        let dir = home.0.join("history/operator");
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        Self {
            home,
            plan,
            policy,
            path: dir.join("grant.json"),
        }
    }
    fn command(&self) -> Command {
        let mut cmd = self.home.command();
        cmd.current_dir(self.home.0.join("project"));
        cmd
    }
    fn write(&self, policy: &Value) {
        fs::write(&self.path, policy.to_string()).unwrap();
        fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    fn apply(&self, expected: i32) -> Value {
        let output = self
            .command()
            .args([
                "grant",
                "apply",
                "--file",
                self.path.to_str().unwrap(),
                "--json",
            ])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(expected),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    }
    fn db(&self) -> Store {
        Store::open(&self.home.0.join("history")).unwrap()
    }
}

#[test]
fn a_grant_is_bound_to_the_reviewed_local_scope() {
    let f = Fixture::new();
    for (name, bad) in [
        ("schema", json!(2)),
        ("principal", json!(4294967295_u32)),
        ("stages", json!(["execution", "judging"])),
        ("partition", json!("0".repeat(64))),
        ("recipients", json!(["remote"])),
        ("ceiling", json!(1)),
        ("input_roots", json!([])),
        ("expires", json!(1)),
        ("plan", json!("0".repeat(64))),
        ("extra", json!("unreviewed")),
    ] {
        let mut policy = f.policy.clone();
        policy[name] = bad;
        f.write(&policy);
        f.apply(2);
    }
    f.write(&f.policy);
    f.apply(0);
    assert!(f.db().history().unwrap().is_empty());
}

#[test]
fn only_private_external_operator_files_are_accepted() {
    let f = Fixture::new();
    f.write(&f.policy);
    let project = f.home.0.join("project");
    let injected = project.join("pack-grant.json");
    fs::copy(&f.path, &injected).unwrap();
    let rejected = f
        .command()
        .args(["grant", "apply", "--file", injected.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(rejected.status.code(), Some(2));
    let ci = f
        .command()
        .env("CI", "1")
        .args(["grant", "apply", "--file", f.path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(ci.status.code(), Some(2));
    fs::set_permissions(&f.path, fs::Permissions::from_mode(0o640)).unwrap();
    f.apply(2);
    fs::remove_file(&f.path).unwrap();
    symlink(&injected, &f.path).unwrap();
    f.apply(2);
    let db = rusqlite::Connection::open(f.home.0.join("history/history.db")).unwrap();
    for table in ["stage_grants", "stage_attempts", "trial_outputs"] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn revocation_blocks_an_already_reserved_attempt() {
    let f = Fixture::new();
    f.write(&f.policy);
    let applied = f.apply(0);
    let grant = applied["ids"]["grant"].as_str().unwrap();
    let plan = f.plan.parse().unwrap();
    let id = || ActivityId::new().unwrap();
    let request = Request {
        plan,
        approval: plan,
        grant: grant.parse().unwrap(),
        run: id(),
        case: "export-flags".into(),
        condition: 0,
        repetition: 1,
        phase: Phase::Execution,
        owner: id(),
        key: id(),
    };
    let mut db = f.db();
    let reservation = db.reserve(&request, None).unwrap();
    f.home.json(&["grant", "revoke", grant], "", 0);
    assert!(db.recorded_trial(&request, reservation.id, id()).is_err());
    assert!(
        db.reserve(
            &Request {
                key: id(),
                ..request
            },
            None
        )
        .is_err()
    );
    let sql = rusqlite::Connection::open(f.home.0.join("history/history.db")).unwrap();
    let state: String = sql
        .query_row("SELECT state FROM stage_attempts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(state, "released");
    assert_eq!(
        sql.query_row("SELECT count(*) FROM trial_outputs", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn changing_directories_cannot_trust_an_operator_file_inside_the_original_input_root() {
    let f = Fixture::new();
    let plan = f.home.json(&["plan", "--skill", "project"], "", 0);
    let mut policy = f.home.json(
        &["grant", "template", plan["ids"]["plan"].as_str().unwrap()],
        "",
        0,
    )["data"]["policy"]
        .clone();
    policy["expires"] = json!(4102444800_i64);
    f.write(&policy);
    f.apply(2);
}
