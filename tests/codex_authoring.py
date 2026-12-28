"""Optional macOS integration check using a pinned client and synthetic sign-in.

Run from the repository root with python3 -IB after a locked build.
The shim redirects the native process to the existing sandboxed mock.
"""
from pathlib import Path
import json
import secrets
import socketserver
import subprocess
import sys
import tempfile
import threading

sys.path.insert(0, str(Path("tests").resolve()))
import codex_loopback as loop

client = loop.pinned_client()
binary = Path("target/debug/mdbench").resolve(strict=True)
model = "gpt-6.3-astra"


class Response(loop.Mock):
    def respond(self, raw):
        self.server.request_body = json.loads(raw)
        assert self.server.request_body["model"] == model
        assert not self.server.request_body.get("tools")
        i = len(self.server.paths)
        if i < 4:
            reply = dict(
                ideas=[
                    dict(
                        quote="Keep order",
                        title="Order ties",
                        risk="Unstable ties",
                        failure="Lost order",
                        impact=5,
                        frequency=2,
                    )
                ]
            )
        elif i == 4:
            reply = dict(
                setup="A followed by B",
                task="Keep the order",
                expected="A B",
                alternative="Items A B",
                checks=["+A B", "+B", "-C"],
                counterexample="B A",
                second_mistake="A C",
            )
        elif i == 5:
            reply = dict(needs_revision=False, reason="Both inputs present")
        else:
            assert b"Keep order" in raw and b"A followed by B" in raw
            assert b"Items A B" not in raw and b"+A B" not in raw
            reply = "A B"
        self.respond_ok(
            loop.completed(
                model,
                reply if isinstance(reply, str) else json.dumps(reply),
                dict(input_tokens=12, output_tokens=7, total_tokens=19),
            )
        )

    def do_POST(self):
        if (
            len(self.server.paths) >= 6
            or self.path != "/v1/responses"
            or self.headers.get_all("Authorization") != ["Bearer " + self.server.dummy]
        ):
            return self.send_error(403)
        if (
            len(self.headers.get_all("Content-Length", [])) != 1
            or "Transfer-Encoding" in self.headers
        ):
            return self.send_error(403)
        size = int(self.headers["Content-Length"])
        assert 0 < size < 256 * 1024
        self.server.paths.append(self.path)
        self.respond(self.rfile.read(size))


with tempfile.TemporaryDirectory(prefix="mdbench-mock-", dir="/private/tmp") as folder:
    root = Path(folder)
    home, work, cfg, tmp = (root / name for name in ("home", "work", "config", "tmp"))
    for path in (home, work, cfg, tmp):
        path.mkdir(mode=0o700)
    with socketserver.TCPServer(("127.0.0.1", 0), Response) as server:
        server.paths = []
        server.dummy = "dummy-" + secrets.token_hex(24)
        port = server.server_address[1]
        loop.check_port(root, port)
        env = dict(
            CFFIXED_USER_HOME=str(home),
            HOME=str(home),
            CODEX_HOME=str(cfg),
            TMPDIR=str(tmp),
            PATH="/usr/bin:/bin",
            MDBENCH_FAKE=server.dummy,
        )
        profile = dict(
            name="mdbench",
            base_url=f"http://127.0.0.1:{port}/v1",
            env_key="MDBENCH_FAKE",
            wire_api="responses",
            request_max_retries=0,
            stream_max_retries=0,
            stream_idle_timeout_ms=3000,
            supports_websockets=False,
        )
        overrides = dict(
            model_provider="mock",
            cli_auth_credentials_store="file",
            check_for_update_on_startup=False,
            approval_policy="never",
        )
        overrides.update({"model_providers.mock." + k: v for k, v in profile.items()})
        args = [
            val for k, v in overrides.items() for val in ("-c", k + "=" + json.dumps(v))
        ]
        shell = home / ".local/bin/codex"
        shell.parent.mkdir(parents=True)
        shell.write_text(
            f"""#!{sys.executable}
import os, sys
if sys.argv[1:]==["login","status"]:
    print("Logged in using ChatGPT")
    sys.exit()
assert sys.argv[1] == "exec" and sys.argv[-1] == "-"
os.chdir({str(work)!r})
cmd = {loop.boxed(client,root,port)!r} + sys.argv[1:-1] + {args!r} + ["-"]
os.execve(cmd[0], cmd, {env!r})
"""
        )
        shell.chmod(0o700)
        t = threading.Thread(target=server.serve_forever, args=(0.05,))
        t.start()
        try:
            skill = root / "Test.md"
            skill.write_text("Keep order")
            kw = dict(
                cwd=root,
                env=dict(HOME=str(home), MDBENCH_HOME=str(root / "history")),
                capture_output=True,
                timeout=40,
            )

            def discover(*args):
                result = subprocess.run([binary, "discover", *args, "--json"], **kw)
                assert result.returncode == 0, (len(server.paths), result.stderr[:200])
                return json.loads(result.stdout)

            def approved(*args):
                approval = discover(*args)["ids"]["approval"]
                return discover(*args, "--approve", approval)

            draft = approved("--skill", skill, "--model", "astra", "--tests", "1")
            data = draft["data"]
            assert len(server.paths) == 5 and data["completed"] == 1
            assert data["tests"][0]["audit"]["reason"] == "Both inputs present"
            draft_id = draft["ids"]["discovery"]
            edit = ["edit", draft_id, "--case", "1"]
            sheet = discover(*edit)["data"]["sheet"]
            (root / "checks.json").write_text(json.dumps(sheet))
            approved(*edit, "--file", "checks.json")
            score = approved("run", draft_id, "--skill", skill)["data"]
            assert len(server.paths) == 6
            assert score["by_model"][model]["average_percent"] == 100
            assert score["result"]["trials"][0]["answer"] == "A B"
            print("Native Codex sandbox verified six loopback requests, including a scored text answer.")
        finally:
            server.shutdown()
            t.join()
assert not root.exists()
