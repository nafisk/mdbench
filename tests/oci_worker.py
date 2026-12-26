"""Trusted operator transport for the pinned offline qualification test only."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
import selectors
import subprocess
import sys
import time

from oci_probe import IMAGE, arguments, container, probe, require

# Interpreted only inside a checked, networkless, single-use container.
LAUNCH = r"""
import json
with open('/probe.txt', 'rb') as file:
    request = json.load(file)
namespace = {}
exec(compile(request["source"], "candidate.py", "exec"), namespace)
value = namespace[request["entry"]](request["input"])
print(json.dumps(value, allow_nan=False))
"""
LIMIT = 16 * 1024
WORKERS = 6


def capture(command, options, timeout=10):
    """Bound both streams during capture, including a non-terminating writer."""
    end = time.monotonic() + timeout
    with subprocess.Popen(command, **options, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as child, selectors.DefaultSelector() as sel:
        try:
            sel.register(child.stdout, selectors.EVENT_READ)
            sel.register(child.stderr, selectors.EVENT_READ)
            output = bytearray()
            while sel.get_map():
                remaining = end - time.monotonic()
                require(remaining > 0, "Execution timed out")
                for key, _ in sel.select(remaining):
                    chunk = os.read(key.fd, LIMIT + 1 - len(output))
                    if not chunk:
                        sel.unregister(key.fileobj)
                        continue
                    require(key.fileobj is child.stdout, "Unexpected diagnostics")
                    output.extend(chunk)
                    require(len(output) <= LIMIT, "Output limit exceeded")
            require(child.wait(timeout=max(0, end - time.monotonic())) == 0 and output,
                    "Missing or failed output")
            return output.decode("utf-8")
        finally:
            if child.poll() is None:
                child.kill()


def observe(profile, request):
    require(type(request) is dict and set(request) == {"entry", "source", "input"}
            and isinstance(request["source"], str) and isinstance(request["entry"], str)
            and request["entry"].isascii() and request["entry"].isidentifier(),
            "Unexpected job")
    payload = json.dumps(request, allow_nan=False).encode()
    require(len(payload) <= LIMIT, "Input limit exceeded")
    with container(*profile, LAUNCH, payload) as (_, _, checked, attach):
        raw = capture(*attach)
        state = checked()["State"]
        require(state["Status"] == "exited" and state["ExitCode"] == 0
                and state["OOMKilled"] is False and not state["Error"], "Incomplete execution")
    return raw


def main():
    profile = probe(**arguments())
    with ThreadPoolExecutor(max_workers=WORKERS) as pool:
        while line := sys.stdin.buffer.readline(WORKERS * LIMIT + 1):
            require(line.endswith(b"\n") and len(line) <= WORKERS * LIMIT, "Invalid batch")
            batch = json.loads(line)
            require(type(batch) is list and 0 < len(batch) <= WORKERS, "Invalid count")
            outputs = list(pool.map(lambda req: observe(profile, req), batch))
            print(json.dumps(dict(batch=hashlib.sha256(line).hexdigest(),
                                  image=IMAGE, outputs=outputs)), flush=True)


if __name__ == "__main__":
    main()
