use super::Home;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
};

pub fn policy(home: &Home, plan: &str) -> Value {
    let mut policy = home.json(&["grant", "template", plan], "", 0)["data"]["policy"].clone();
    policy["expires"] = json!(4102444800_i64);
    policy
}

pub fn apply(home: &Home, policy: Value, filename: &str, work: &str) -> String {
    let dir = home.0.join("history/operator");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .unwrap();
    let file = dir.join(filename);
    fs::write(&file, policy.to_string()).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let work = home.0.join(work);
    fs::create_dir_all(&work).unwrap();
    let result = home
        .command()
        .current_dir(work)
        .args(["grant", "apply", "--file", file.to_str().unwrap(), "--json"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice::<Value>(&result.stdout).unwrap()["ids"]["grant"]
        .as_str()
        .unwrap()
        .to_owned()
}
