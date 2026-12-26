"""Operator-only inert Linux probe. Never used for admission or candidate code."""
import argparse
import json
from pathlib import Path
import re
import secrets
import subprocess
import tempfile
import time


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


# An approved probe image needs Python 3 and a cgroup v2 filesystem.
PROBE = r"""
import os, pathlib, time
P = pathlib.Path
def check(ok):
    if not ok:
        raise SystemExit(2)
check(os.geteuid() == os.getegid() == 65534)
check(P('/probe.txt').read_text() == 'readonly')
check(os.statvfs('/').f_flag & os.ST_RDONLY)
check(os.statvfs('/probe.txt').f_flag & os.ST_RDONLY)
check(set(os.listdir('/sys/class/net')) == {'lo'})
check(not P('/var/run/docker.sock').exists())
check(not P('/run/secrets').exists())
check('NoNewPrivs:\t1' in P('/proc/self/status').read_text())
cg = P('/sys/fs/cgroup')
check(int((cg/'pids.max').read_text()) == 16)
check(int((cg/'memory.max').read_text()) == 67108864)
check(int((cg/'memory.swap.max').read_text()) == 0)
quota, period = map(int, (cg/'cpu.max').read_text().split())
check(quota * 2 == period)
tmp = os.statvfs('/tmp')
check(tmp.f_blocks * tmp.f_frsize <= 1048576)
P('/tmp/ok').write_text('temporary')
for name in ('/probe.txt', '/write', '/root/forbidden'):
    try:
        with open(name, 'ab'):
            pass
    except OSError:
        continue
    raise SystemExit(3)
print('isolated', flush=True)
time.sleep(30)
"""


def create_args(image, marker, label):
    require(re.fullmatch(r"sha256:[a-f0-9]{64}", image), "Expected a local image ID")
    require(marker.is_absolute() and "," not in str(marker), "Ambiguous bind source")
    return [
        "create", "--pull=never", "--label", label, "--network=none",
        "--user=65534:65534", "--read-only", "--cap-drop=ALL",
        "--security-opt=no-new-privileges", "--pids-limit=16", "--cpus=0.5",
        "--memory=64m", "--memory-swap=64m", "--ipc=none",
        "--tmpfs=/tmp:rw,noexec,nosuid,nodev,size=1m,mode=1777",
        "--mount", f"type=bind,src={marker},dst=/probe.txt,readonly",
        "--entrypoint=/usr/bin/python3", image, "-I", "-B", "-c", PROBE,
    ]


def probe(engine, socket, engine_id, image):
    require(engine.is_absolute() and engine.is_file(), "Expected approved executable")
    require(socket.is_absolute() and socket.is_socket(), "Local socket unavailable")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        marker = root / "input"
        marker.write_text("readonly")
        marker.chmod(0o444)
        label = "mdbench.probe=" + secrets.token_hex(16)
        create = create_args(image, marker, label)

        def docker(*args):
            return subprocess.run(
                [engine, "--host", "unix://" + str(socket), *args],
                env={"HOME": str(root), "DOCKER_CONFIG": str(root)}, cwd=root,
                stdin=subprocess.DEVNULL, capture_output=True, text=True,
                check=True, timeout=10,
            ).stdout.strip()

        def owned():
            return docker("ps", "-aq", "--no-trunc", "--filter", "label=" + label).splitlines()

        host = docker("info", "--format", "{{.OSType}} {{.ID}} {{.CgroupVersion}}")
        require(host == f"linux {engine_id} 2", "Unexpected engine or cgroups")
        info = json.loads(docker("image", "inspect", image))[0]
        require(info["Id"] == image and info["Os"] == "linux", "Unexpected image")
        require(not info["Config"].get("Volumes"), "Image adds writable volumes")
        require(not owned(), "Unexpected prior probe")
        try:
            cid = docker(*create)
            require(re.fullmatch("[a-f0-9]{64}", cid) and owned() == [cid], "Ownership mismatch")
            docker("start", cid)
            deadline = time.monotonic() + 5
            while docker("logs", cid) != "isolated":
                require(time.monotonic() < deadline, "Probe did not confirm limits")
                time.sleep(0.1)
            docker("kill", "--signal=KILL", cid)
            require(docker("wait", cid) == "137", "Unexpected termination")
        finally:
            for handle in owned():
                require(re.fullmatch("[a-f0-9]{64}", handle), "Bad probe handle")
                docker("rm", "--force", "--volumes", handle)
            require(not owned(), "Cleanup incomplete")
        print("Inert checks passed for", host, image, "No profile was enabled.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--socket", type=Path, required=True)
    parser.add_argument("--engine-id", required=True)
    parser.add_argument("--image", required=True)
    probe(**vars(parser.parse_args()))
