use super::*;

const MODEL: &str = "gemini-4-neon-xhigh";

pub(super) const CLIENT: Client = Client {
    binary: "agy",
    preferred: Some(".gemini/bin/agy"),
    model: MODEL,
    check: &["models"],
    ready,
    help: "Open agy to sign in and check that agy models lists Neon XHigh.",
    request,
    response,
};

fn ready(text: &str) -> bool {
    text.trim() == MODEL
        || text
            .lines()
            .any(|line| line.split_once('\t') == Some((MODEL, "gemini neon (xhigh)")))
            && !["status: unavailable", "not logged in", "access denied"]
                .iter()
                .any(|s| text.contains(s))
}

fn request(cmd: &mut Command, request: String) -> String {
    let settings = json!({"permissions":{"deny":[
                "read_file(*)","write_file(*)","command(*)","unsandboxed(*)",
                "read_url(*)","execute_url(*)","mcp(*)","mcp(*/*)"]}});
    cmd.args([
        "--model",
        MODEL,
        "--disable-slash-commands",
        "--sandbox",
        "--settings",
        &settings.to_string(),
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--print-timeout",
        "180s",
    ]);
    format!(
        "{}\n",
        json!({"event":"user","message":{"content":request}})
    )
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
        match e["event"].as_str() {
            Some("init") if !initialized && e["init"]["model"] == MODEL => initialized = true,
            Some("step_update")
                if initialized
                    && matches!(
                        e["step_update"]["step_type"].as_str(),
                        Some("user_input" | "agent_response" | "checkpoint")
                    ) => {}
            Some("result") if initialized && e["result"]["status"] == "SUCCESS" => {
                answer = Some(
                    e["result"]["response"]
                        .as_str()
                        .ok_or_else(failure)?
                        .to_owned(),
                );
                complete = true;
            }
            _ => return Err(failure()),
        }
    }
    answer
        .filter(|s| complete && s.len() <= 65536)
        .ok_or_else(failure)
}
