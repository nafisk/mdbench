use super::Home;
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
};

pub fn grant(home: &Home, plan: &str) -> String {
    let mut policy = home.json(&["grant", "template", plan], "", 0)["data"]["policy"].clone();
    policy["expires"] = json!(4102444800_i64);
    let dir = home.0.join("history/operator");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .unwrap();
    let file = dir.join("local.json");
    fs::write(&file, policy.to_string()).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let work = home.0.join("operator-work");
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

pub fn run(home: &Home, p: &Value, key: &str, expected: i32) -> Value {
    let id = p["ids"]["plan"].as_str().unwrap();
    home.json(&["review", id], "", 0);
    let g = grant(home, id);
    let args = ["run", id, "--approve", id, "--grant", &g, "--request", key];
    let outcome = home.json(&args, "", expected);
    let duplicate = home.json(&args, "", expected);
    assert_eq!(duplicate["ids"], outcome["ids"]);
    let record = home.json(&["request", "show", key], "", 0);
    assert_eq!(record["ids"]["request"], outcome["ids"]["request"]);
    outcome
}
