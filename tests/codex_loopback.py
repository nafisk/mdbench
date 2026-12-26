"""Opt-in macOS rehearsal for the pinned packaged client. No live endpoint option."""
import argparse
import hashlib
import http.server
import json
from pathlib import Path
import secrets
import socket
import socketserver
import subprocess
import sys
import tempfile
import threading

CLIENT_SHA256 = "80203a1d83c9e8ec14ae4089f33adc3cd0d9df1007498cb129f14b2fe811316c"
MODEL = "fixture-2026-04-01"
ANSWER = '{"stage":"execute","answer":"mock-accepted"}'
SCHEMA = {
    "type": "object",
    "properties": {"stage": {"type": "string", "enum": ["execute"]}, "answer": {"type": "string"}},
    "required": ["stage", "answer"],
    "additionalProperties": False,
}
PROFILE = """(version 1)
(deny default)
(allow process-exec (literal (param "CLIENT")))
(allow sysctl-read)
(allow mach-lookup (global-name "com.apple.cfprefsd.daemon") (global-name "com.apple.cfprefsd.agent"))
(allow ipc-posix-shm-read-data (ipc-posix-name-regex #"^apple[.]cfprefs[.]([0-9]+|daemon)v1$"))
(allow file-read-metadata)
(deny file-read* (subpath "/Users"))
(allow file-read* (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share")
    (literal "/") (literal "/dev/null") (literal "/dev/random") (literal "/dev/urandom")
    (literal (param "CLIENT")))
(allow file-map-executable)
(allow file-read* file-write* (subpath (param "ROOT")))
(allow network-outbound (remote tcp (param "ADDRESS")))
"""


def boxed(client, root, port):
    return ["/usr/bin/sandbox-exec", "-D", f"CLIENT={client}", "-D", f"ROOT={root}",
            "-D", f"ADDRESS=localhost:{port}", "-p", PROFILE, str(client)]


def check_port(root, port, *, blocked=None):
    # Exercise both sides of the rule without contacting an external address.
    if blocked is None:
        with socket.socket() as other:
            other.bind(("127.0.0.1", 0))
            other.listen()
            return check_port(root, port, blocked=other.getsockname()[1])
    for dest in (port, blocked):
        cmd = boxed("/usr/bin/nc", root, port) + ["-nvz", "127.0.0.1", str(dest)]
        result = subprocess.run(cmd, env={}, cwd=root, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=3)
        if dest == port:
            assert result.returncode == 0
        else:
            assert result.returncode and b"Operation not permitted" in result.stderr


def completed(model, text, usage):
    item = dict(id="msg_local", type="message", role="assistant", status="completed",
                content=[dict(type="output_text", text=text, annotations=[])])
    return dict(id="resp_local", object="response", status="completed", output=[item],
                model=model, usage=usage)


def response_for(mode):
    return completed("unexpected" if mode == "model-change" else MODEL,
                     "{}" if mode == "bad-schema" else ANSWER,
                     dict(input_tokens=12, output_tokens=7, total_tokens=19))


def events(response):
    item, = response["output"]
    yield dict(type="response.created", response=dict(response, output=[], status="in_progress"))
    yield dict(type="response.output_item.added", output_index=0,
               item=dict(item, status="in_progress", content=[]))
    yield dict(type="response.output_item.done", item=item, output_index=0)
    yield dict(type="response.completed", response=response)


class Mock(http.server.BaseHTTPRequestHandler):
    timeout = 2

    def log_message(self, *args):
        pass  # Never log HTTP headers, bodies or credentials.

    def do_POST(self):
        server = self.server
        if self.headers.get_all("Authorization") != ["Bearer " + server.dummy]:
            return self.send_error(403)
        server.paths.append(self.path)
        size = int(self.headers.get("Content-Length", "0"))
        if (server.paths != ["/v1/responses"] or not 0 < size <= 256 * 1024
                or len(self.headers.get_all("Content-Length", [])) != 1
                or "Transfer-Encoding" in self.headers):
            return self.send_error(403)
        raw = self.rfile.read(size)
        if len(raw) != size:
            return self.send_error(400)
        self.respond(raw)

    def respond(self, raw):
        server = self.server
        server.request_body = json.loads(raw)
        if server.mode == "retry":
            return self.send_error(503)
        if server.mode == "redirect":
            self.send_response(307)
            self.send_header("Location", "/blocked")
            self.end_headers()
            return
        self.respond_ok(response_for(server.mode))

    def respond_ok(self, response):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        for event in events(response):
            self.wfile.write(("data: " + json.dumps(event) + "\n\n").encode())


def launch(client, root, server):
    home, work, cfg, tmp = (root / name for name in ("home", "work", "config", "tmp"))
    for folder in (home, work, cfg, tmp):
        folder.mkdir(mode=0o700)
    env = dict(CFFIXED_USER_HOME=str(home), HOME=str(home), CODEX_HOME=str(cfg), TMPDIR=str(tmp),
               PATH="/usr/bin:/bin", MDBENCH_FAKE=server.dummy)
    port = server.server_address[1]
    skill = " REVIEWED_SKILL" if server.mode == "skill" else ""
    (cfg / "config.toml").write_text(f"""model_provider="mock"
model="{MODEL}"
model_instructions_file="{root}/common.md"
developer_instructions="USE_ONLY_SYNTHETIC_DATA{skill}"
project_doc_max_bytes=0
check_for_update_on_startup=false
approval_policy="never"
cli_auth_credentials_store="file"
[model_providers.mock]
name="mdbench"
base_url="http://127.0.0.1:{port}/v1"
env_key="MDBENCH_FAKE"
wire_api="responses"
request_max_retries=0
stream_max_retries=0
stream_idle_timeout_ms=3000
supports_websockets=false
[features]
shell_tool=false
unified_exec=false
apps=false
plugins=false
hooks=false
shell_snapshot=false
goals=false
view_image=false
image_generation=false
in_app_chat=false
multi_agent_v2=false
sleep_tool=false
skip_host_skill_discovery=true
[agents]
enabled=false
[analytics]
enabled=false
""")
    (root / "common.md").write_text("MDBENCH_COMMON")
    (root / "schema.json").write_text(json.dumps(SCHEMA))
    if server.mode == "ambient":
        (work / "AGENTS.md").write_text("AMBIENT_INSTRUCTION")
        nested = work / ".agents/skills/ambient-probe"
        nested.mkdir(parents=True)
        (nested / "SKILL.md").write_text(
            "---\nname: ambient-probe\ndescription: AMBIENT_DESCRIPTION\n---\nAMBIENT_BODY")
    cmd = boxed(client, root, port) + [
        "exec", "--strict-config", "--json", "--ephemeral", "--skip-git-repo-check",
        "--ignore-rules", "--no-read-memories", "--no-subagents", "--web-search", "disabled",
        "--sandbox", "read-only", "--output-last-message", str(root / "answer"),
        "--output-schema", str(root / "schema.json"), "-",
    ]
    prompt = b"ALTERED_PROMPT" if server.mode == "prompt-change" else b"SYNTHETIC_PROMPT"
    return subprocess.run(cmd, cwd=work, env=env, input=prompt,
                          capture_output=True, timeout=15)


def run(client, mode):
    with tempfile.TemporaryDirectory(prefix="mdbench-mock-", dir="/private/tmp") as directory:
        root = Path(directory)
        with socketserver.TCPServer(("127.0.0.1", 0), Mock) as server:
            server.dummy = "dummy-" + secrets.token_hex(24)
            server.mode, server.paths = mode, []
            thread = threading.Thread(target=server.serve_forever, args=(0.05,))
            thread.start()
            try:
                check_port(root, server.server_address[1])
                result = launch(client, root, server)
            finally:
                server.shutdown()
                thread.join()
        assert server.fileno() == -1
        # The diagnostic pins observed behavior, including reasons to reject this
        # client. Passing this test can never qualify a live profile.
        assert server.paths == (["/v1/responses", "/blocked"] if mode == "redirect"
                                else ["/v1/responses"])
        req = server.request_body
        body = json.dumps(req)
        assert server.dummy not in body and server.dummy.encode() not in result.stdout + result.stderr
        assert req["model"] == MODEL and req["stream"] is True and req["store"] is False
        fmt = req["text"]["format"]
        assert fmt["strict"] is True and fmt["schema"] == SCHEMA
        for marker in ("MDBENCH_COMMON", "USE_ONLY_SYNTHETIC_DATA", "SYNTHETIC_PROMPT"):
            assert body.count(marker) == 1
        assert body.count("REVIEWED_SKILL") == int(mode == "skill")
        assert not any(k in body for k in ("AMBIENT_INSTRUCTION", "AMBIENT_DESCRIPTION", "AMBIENT_BODY"))
        assert ("ambient-probe" in body) == (mode == "ambient")
        assert not list(root.rglob("rollout-*.jsonl"))
        tools = [item.get("name", item["type"]) for item in req["tools"]]
        answer = root / "answer"
        final = answer.read_text().strip() if answer.is_file() else ""
        log = [json.loads(line) for line in result.stdout.splitlines()]
        assert all(e.get("item", {}).get("type") in (None, "agent_message", "error") for e in log)
        assert tools == ["message_user"] and "max_output_tokens" not in req
        if mode in ("retry", "redirect"):
            assert result.returncode != 0 and not final
        else:
            expected = "{}" if mode == "bad-schema" else ANSWER
            assert result.returncode == 0 and final == expected
            assert [event["item"]["text"] for event in log
                    if event.get("item", {}).get("type") == "agent_message"] == [expected]
            assert log[-1]["type"] == "turn.completed"
            usage = log[-1]["usage"]
            assert (usage["input_tokens"], usage["output_tokens"]) == (12, 7)
            if mode == "model-change":
                assert "unexpected" not in result.stdout.decode()
        print(f"{mode}: {len(server.paths)} authenticated POST(s), client exit {result.returncode}")
    assert not root.exists()


def pinned_client():
    if not __debug__ or sys.platform != "darwin":
        raise SystemExit("Use unoptimized Python on the reviewed macOS host.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--client", type=Path, required=True)
    client = parser.parse_args().client.resolve(strict=True)
    with client.open("rb") as binary:
        if hashlib.file_digest(binary, "sha256").hexdigest() != CLIENT_SHA256:
            raise SystemExit("Unreviewed client. No test started.")
    return client


if __name__ == "__main__":
    client = pinned_client()
    for case in ("baseline", "skill", "ambient", "retry", "redirect", "model-change", "bad-schema"):
        run(client, case)
    print("Local observations reproduced. Live qualification blocked.")
