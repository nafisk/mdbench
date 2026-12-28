use super::*;

const MODEL: &str = "gpt-6.3-astra";

pub(super) const CLIENT: Client = Client {
    binary: "codex",
    preferred: None,
    model: MODEL,
    check: &["login", "status"],
    ready,
    help: "Check codex login status. Sign in with ChatGPT using codex login.",
    request,
    response,
};

fn ready(text: &str) -> bool {
    matches!(
        text.trim(),
        "logged in using chatgpt" | "logged in with chatgpt"
    )
}

fn request(cmd: &mut Command, request: String) -> String {
    cmd.args([
        "exec",
        "--model",
        MODEL,
        "--ephemeral",
        "--json",
        "--skip-git-repo-check",
        "--ignore-user-config",
        "--enable",
        "skip_host_skill_discovery",
        // The pinned client otherwise emits a feature notice as an
        // error event. Continue rejecting every actual error event.
        "-c",
        "suppress_unstable_features_warning=true",
        "--no-read-memories",
        "--no-subagents",
        "--web-search",
        "disabled",
        "--sandbox",
        "read-only",
        "-c",
        "project_doc_max_bytes=0",
    ]);
    for feature in [
        "shell_tool",
        "shell_snapshot",
        "unified_exec",
        "goals",
        "sleep_tool",
        "multi_agent_v2",
        "in_app_chat",
        "hooks",
        "apps",
        "plugins",
        "image_generation",
        "view_image",
    ] {
        cmd.args(["--disable", feature]);
    }
    cmd.arg("-");
    request
}

fn response(lines: &str) -> Result<String> {
    let mut answer = None;
    let mut complete = false;
    let mut initialized = false;
    for line in lines.lines().filter(|s| !s.trim().is_empty()) {
        let e = event(line)?;
        if complete || e.get("model").is_some_and(|m| m != MODEL) {
            return Err(failure());
        }
        match e["type"].as_str() {
            Some("thread.started") if !initialized => initialized = true,
            Some("turn.started") if initialized => {}
            Some("item.started" | "item.completed" | "item.updated") if initialized => {
                let item = &e["item"];
                match item["type"].as_str() {
                    Some("reasoning") => {}
                    Some("agent_message") if answer.is_none() => {
                        if e["type"] == "item.completed" {
                            answer = Some(item["text"].as_str().ok_or_else(failure)?.to_owned());
                        }
                    }
                    _ => return Err(failure()),
                }
            }
            Some("turn.completed") if initialized => complete = true,
            _ => return Err(failure()),
        }
    }
    answer
        .filter(|s| complete && s.len() <= 65536)
        .ok_or_else(failure)
}
