"""Loopback HTTP edges for tests/codex_transport.rs. The parent owns the review."""
from contextlib import contextmanager
from datetime import datetime, timezone
import http.client
import json
from pathlib import Path
import secrets
import socketserver
import sys
import tempfile
import threading

from codex_loopback import (ANSWER, MODEL, SCHEMA, Mock, check_port, launch, pinned_client,
                            completed)


@contextmanager
def listener(handler, mode):
    with socketserver.TCPServer(("127.0.0.1", 0), handler) as server:
        server.mode, server.paths = mode, []
        server.dummy = "dummy-" + secrets.token_hex(24)
        thread = threading.Thread(target=server.serve_forever, args=(0.05,))
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()
    assert server.fileno() == -1


class Provider(Mock):
    """The upstream mock returns one non-streamed response to the transport."""
    def respond_ok(self, response):
        mode = self.server.mode
        if mode == "tool":
            response["output"] = [dict(type="function_call", name="unexpected")]
        if mode == "partial":
            response["status"] = "incomplete"
        if mode == "over-limit":
            response["usage"].update(output_tokens=129, total_tokens=141)
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(response).encode())


def exchange(frame):
    print(json.dumps(frame), flush=True)
    return json.loads(sys.stdin.buffer.readline(1024 * 1024))


class Gateway(Mock):
    """A private pipe to Rust. Neither client headers nor client URLs are forwarded."""
    def respond(self, raw):
        server = self.server
        server.original = json.loads(raw)
        frame = exchange(dict(request=raw.decode(), root=str(server.root),
                              date=datetime.now(timezone.utc).date().isoformat()))
        if "post" in frame:
            upstream = server.provider
            connection = http.client.HTTPConnection("127.0.0.1", upstream.server_address[1], timeout=3)
            try:
                connection.request("POST", "/v1/responses", frame["post"].encode(),
                                   {"Content-Type": "application/json",
                                    "Authorization": "Bearer " + upstream.dummy})
                reply = connection.getresponse()
                # HTTPConnection performs no automatic redirect or retry.
                frame = exchange(dict(status=reply.status, body=reply.read(65537).decode()))
            finally:
                connection.close()
        if "blocked" in frame:
            return self.send_error(403)
        # Construct new events solely from the verified receipt.
        self.respond_ok(completed(frame["model"], frame["body"], frame["usage"]))


def run(client, mode):
    with tempfile.TemporaryDirectory(prefix="mdbench-mock-", dir="/private/tmp") as directory:
        root = Path(directory)
        with listener(Provider, mode) as upstream, listener(Gateway, mode) as gateway:
            gateway.provider, gateway.root = upstream, root
            check_port(root, gateway.server_address[1], blocked=upstream.server_address[1])
            result = launch(client, root, gateway)
        assert gateway.paths == ["/v1/responses"]
        for dummy in (gateway.dummy, upstream.dummy):
            assert dummy.encode() not in result.stdout + result.stderr
        assert gateway.dummy != upstream.dummy
        assert [t["name"] for t in gateway.original["tools"]] == ["message_user"]
        assert ("ambient-probe" in json.dumps(gateway.original)) == (mode == "ambient")
        if mode in ("ambient", "revoked", "prompt-change"):
            assert upstream.paths == []
        else:
            assert upstream.paths == ["/v1/responses"]
            parts = ["MDBENCH_COMMON", "USE_ONLY_SYNTHETIC_DATA"]
            if mode == "skill":
                parts.append("REVIEWED_SKILL")
            inputs = [dict(role="developer", content=s) for s in parts]
            inputs.append(dict(role="user", content="SYNTHETIC_PROMPT"))
            assert upstream.request_body == dict(
                input=inputs, model=MODEL, stream=False, store=False, max_output_tokens=128,
                tools=[], tool_choice="none", parallel_tool_calls=False,
                text=dict(format=dict(type="json_schema", name="codex_output_schema",
                                      strict=True, schema=SCHEMA)))
        messages = [json.loads(line).get("item", {}) for line in result.stdout.splitlines()]
        assert all(m.get("type") in (None, "agent_message", "error") for m in messages)
        final = [m["text"] for m in messages if m.get("type") == "agent_message"]
        answer = root / "answer"
        if mode in ("baseline", "skill"):
            assert result.returncode == 0 and final == [ANSWER] and answer.read_text().strip() == ANSWER
        else:
            assert result.returncode != 0 and not final and not (answer.exists() and answer.read_bytes())
        assert not list(root.rglob("rollout-*.jsonl"))
    assert not root.exists()


if __name__ == "__main__":
    run(pinned_client(), sys.stdin.readline().strip())
