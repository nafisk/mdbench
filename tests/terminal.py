"""Run the actual binary and a test-only panic handler inside a pseudoterminal."""
import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time


# OpenTUI writes only changed cells. Retain the rows between synchronized frames
# so a word whose middle letter did not change is still visible to assertions.
screens = {}
pending = {}
frame_start = b"\x1b[?2026h"
frame_end = b"\x1b[?2026l"


def painted(fd, data):
    rows = screens[fd]
    for y, x, content in re.findall(rb"\x1b\[(\d+);(\d+)H((?:\x1b\[[0-9;]*m|[^\x1b])*)", data):
        row, col = int(y) - 1, int(x) - 1
        if 0 <= row < len(rows):
            text = re.sub(rb"\x1b\[[0-9;]*m", b"", content).decode(errors="replace")
            rows[row][col:col+len(text)] = text
    return "\n".join("".join(line) for line in rows).encode()


def apply_grant(cli, plan, path):
    policy = cli("grant", "template", plan)["data"]["policy"]
    policy["expires"] = int(time.time()) + 3600
    path.parent.mkdir(mode=0o700, exist_ok=True)
    path.write_text(json.dumps(policy))
    path.chmod(0o600)
    return cli("grant", "apply", "--file", path)["ids"]["grant"]


def wait_for(condition, label):
    end = time.monotonic() + 8
    while not condition():
        assert time.monotonic() < end, label
        time.sleep(0.01)


def receive(fd, process, until):
    buf = bytearray(pending.pop(fd, b""))
    consumed = 0
    # Running evaluations may spend several seconds on each group of trials.
    evaluation = until == b"Average"
    deadline = time.monotonic() + (60 if evaluation else 8)
    stall = time.monotonic() + 15
    last = painted(fd, b"")
    while time.monotonic() < min(deadline, stall):
        if not select.select([fd], [], [], 0.1)[0]:
            if process.poll() is not None:
                break
            continue
        chunk = os.read(fd, 65536)
        if not chunk:
            break
        buf.extend(chunk)
        end = buf.rfind(frame_end, consumed)
        if not until or end == -1:
            continue
        end += len(frame_end)
        complete = buf[consumed:end]
        consumed = end
        screen = painted(fd, complete)
        if until in screen or (until == frame_start and frame_start in complete):
            pending[fd] = buf[end:]
            return buf[:end]
        if screen != last:
            stall = time.monotonic() + 15
            last = screen
    assert not until and process.poll() is not None, (until, last.decode(errors="replace"))
    return buf


def mixed_pipes(binary):
    master, slave = pty.openpty()
    try:
        for stdin, stdout in [(slave, subprocess.PIPE), (subprocess.DEVNULL, slave)]:
            for args in [[], ["SKILL.md", "--json"]]:
                result = subprocess.run([binary, *args], stdin=stdin, stdout=stdout,
                                        stderr=subprocess.PIPE, env={}, timeout=5)
                assert result.returncode == 2 and b"\x1b" not in result.stderr
                output = result.stdout
                if stdout == slave:
                    output = os.read(master, 8192) if select.select([master], [], [], 0)[0] else b""
                if args:
                    assert json.loads(output)["errors"]
                else:
                    assert not output and b"needs a terminal" in result.stderr
    finally:
        os.close(slave)
        os.close(master)


def exercise(command, action, marker, history=None, workflow=None):
    master, slave = pty.openpty()
    screens[master] = [[" "] * 80 for _ in range(24)]
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        saved = termios.tcgetattr(slave)
        # Darwin adds a status bit after the very first write, even for echo.
        os.write(slave, b".")
        os.read(master, 1)
        flags = fcntl.fcntl(slave, fcntl.F_GETFL)
        with tempfile.TemporaryDirectory() as d:
            d = str(Path(d).resolve())
            env = dict(TERM="xterm-256color", HOME=d, MDBENCH_HOME=history or d + "/history",
                       NO_COLOR="1")
            with subprocess.Popen(command, stdin=slave, stdout=slave, stderr=slave, env=env) as proc:
                try:
                    initial = receive(master, proc, marker)
                    assert b"\x1b[?1049h" in initial and termios.tcgetattr(slave) != saved
                    if workflow:
                        workflow(master, proc, Path(d), env)
                    if history and not workflow:
                        for key, text in [
                            (b"\r", b"Simulation"), (b"\r", b"Result"),
                            (b"o", b"Saved answer"), (b"\x1b", b"Result"),
                            (b"t", b"export.py"), (b"1", b"Source"),
                            (b"\x1b", b"Test"), (b"E", b"Expected"),
                            (b"\x1b", b"Average"), (b"\x1b", b"mdBench"),
                        ]:
                            os.write(master, key)
                            receive(master, proc, text)
                    if action == b"Q":
                        for key, text in [
                            (b"i", b"Original sample"), (b"\x1b", b"I Inspect"),
                            (b"b", b"Use text"),
                            (b"\x1b[200~QEscLiteral\x1b[201~", b"QEscLiteral"),
                            (b"\x1bOQ", b"Normal"), (b"\x1bOQ", b"Off"),
                            (b"\t", b"\x1b[?2026h"), (b"\r", b"Pasted"),
                            (b"i", b"QEscLiteral"), (b"\x1b", b"I Inspect"),
                        ]:
                            os.write(master, key)
                            receive(master, proc, text)
                    if isinstance(action, bytes):
                        os.write(master, action)
                    else:
                        proc.send_signal(action)
                    final = receive(master, proc, None)
                    assert termios.tcgetattr(slave) == saved, action
                    assert b"\x1b[?1049l" in final, bytes(final[-500:])
                    assert b"\x1b[?25h" in final, bytes(final[-500:])
                    assert fcntl.fcntl(slave, fcntl.F_GETFL) == flags
                    if action == b"x":
                        assert proc.returncode and b"test terminal unwind" in final
                    else:
                        assert proc.returncode == 0, (action, proc.returncode)
                finally:
                    if proc.poll() is None:
                        proc.kill()
    finally:
        pending.pop(master, None)
        del screens[master]
        os.close(slave)
        os.close(master)
    print("Terminal restored after", action)


if __name__ == "__main__":
    binary = Path("target/debug/mdbench").resolve()
    if len(sys.argv) == 3:
        exercise([sys.argv[1]], b"q", b"mdBench", sys.argv[2])
        sys.exit(0)
    mixed_pipes(binary)
    for action in (b"q", b"\x03", signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        exercise([binary], action, b"New evaluation")
    exercise([binary, "SKILL.md"], b"q", b"New evaluation")
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder, "SKILL.md").resolve()
        file.write_text("Original sample")
        exercise([binary, file], b"Q", b"New evaluation")
        assert file.read_text() == "Original sample"
    output = subprocess.check_output(
        ["cargo", "test", "--locked", "--offline", "--features", "tui", "--bin", "mdbench",
         "--no-run", "--message-format=json"], text=True,
    )
    harness, = [entry["executable"] for entry in map(json.loads, output.splitlines())
                if entry.get("executable") and entry["profile"]["test"]]
    exercise([harness, "--ignored", "--exact", "ui::tests::panic_in_terminal", "--nocapture"], b"x", b"New evaluation")
