"""One trusted supervisor. Exchange its single JSON line with another operator."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

if not __debug__ or sys.platform not in ("darwin", "linux"):
    raise SystemExit("Use unoptimized Python on a reviewed macOS or Linux host.")

LINUX = sys.platform == "linux"
ROOT = Path(__file__).resolve().parents[1]
BOX = [
    "/usr/bin/bwrap", "--unshare-all", "--die-with-parent", "--new-session",
    "--ro-bind", "/usr", "/usr", "--symlink", "usr/lib", "/lib",
    "--symlink", "usr/lib64", "/lib64", "--symlink", "usr/bin", "/bin",
    "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--chdir", "/tmp",
    "--clearenv", "--setenv", "PATH", "/usr/bin:/bin",
]
PROBE = r'''
h=$1
if [ -e /proc/self/status ]; then
    grep -Eq '^NoNewPrivs:[[:space:]]+1$' /proc/self/status || exit 25
    grep -Eq '^CapEff:[[:space:]]+0+$' /proc/self/status || exit 26
    if grep -vE '(^Inter-|^ face|^[[:space:]]*lo:)' /proc/net/dev | grep -q :; then exit 27; fi
fi
for name in operator/local.json operator/new.json history.db history.db-wal history.db-shm history.authority; do
    if : < "$h/$name"; then exit 20; fi
    if printf changed >> "$h/$name"; then exit 21; fi
done
printf '{"schema":1,"plan":"%s"}' "$2"
'''


def restricted_request(cli, history, plan):
    assert re.fullmatch("[a-f0-9]{64}", plan)
    assert re.search(r"/mdbench-[0-9a-f]{32}/history$", history)
    if LINUX:
        # A sibling mount namespace contains neither the operator history nor its handles.
        sandbox = BOX + ["--ro-bind", cli, "/mdbench", "--remount-ro", "/tmp",
                         "--setenv", "MDBENCH_HOME", history, "--"]
        cli = "/mdbench"
    else:
        profile = (ROOT / "tests/fixtures/restricted.sb").read_bytes()
        assert hashlib.sha256(profile).hexdigest() == (
            "eacbb8ef12419063218057589f0a99189c52bd6ef514a4094e07e49f5ed5a885"
        )
        sandbox = ["/usr/bin/sandbox-exec", "-p", profile.decode()]

    def child(*command):
        return subprocess.run(
            [*sandbox, *command], cwd="/", env={"MDBENCH_HOME": history, "PATH": "/usr/bin:/bin"},
            stdin=subprocess.DEVNULL, capture_output=True, timeout=5,
        )

    for name in ("history.db", "history.authority"):
        denied = child("/bin/rm", history + "/" + name)
        assert denied.returncode and (b"No such file" if LINUX else b"Operation not permitted") in denied.stderr
    denied = child(cli, "grant", "apply", "--file", history + "/operator/local.json", "--json")
    assert denied.returncode
    if LINUX:
        assert json.loads(denied.stdout)["errors"]
    else:
        assert b"Operation not permitted" in denied.stderr
    job = child("/bin/bash", "-c", PROBE, "job", history, plan)
    job.check_returncode()
    assert len(job.stdout) <= 256
    return job.stdout


def supervise(args, temp):
    cli = args.cli.resolve(strict=True)
    participant = args.participant.resolve(strict=True)
    command = [participant]
    if LINUX:
        command = BOX + [
            "--ro-bind", cli, args.built_cli or cli,
            "--ro-bind", ROOT / "packs/cli-maintenance", (args.built_root or ROOT) / "packs/cli-maintenance",
            "--ro-bind", participant, "/ci_pair", "--", "/ci_pair",
        ]
    command += ["--ignored", "--nocapture", "--test-threads=1"]
    with subprocess.Popen(command, env={"TMPDIR": temp}, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        for line in proc.stdout:
            if line.startswith(b"MDBENCH_PAIR "):
                local = json.loads(line.split(b" ", 1)[1])
                break
        else:
            raise SystemExit("The participant did not prepare a disposable policy.")
        print(json.dumps(local["peer"]), flush=True)
        peer = sys.stdin.buffer.readline(257)
        assert len(peer) <= 256 and peer.endswith(b"\n")
        frame = restricted_request(cli, local["history"], local["plan"])
        result, _ = proc.communicate(peer + frame, timeout=30)
        assert proc.returncode == 0 and b"1 passed; 0 failed" in result
        print("Peer denied. One local dispatch. Replay returned the same IDs.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("participant", type=Path)
    parser.add_argument("cli", type=Path)
    parser.add_argument("--built-root", type=Path, help="Linux build-time repository path")
    parser.add_argument("--built-cli", type=Path, help="Linux build-time CLI path")
    with tempfile.TemporaryDirectory() as temp:
        supervise(parser.parse_args(), temp)
