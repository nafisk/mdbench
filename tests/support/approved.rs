use super::Home;
use serde_json::Value;
#[path = "grant_file.rs"]
mod grant_file;

pub fn grant(home: &Home, plan: &str) -> String {
    grant_file::apply(
        home,
        grant_file::policy(home, plan),
        "local.json",
        "operator-work",
    )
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
