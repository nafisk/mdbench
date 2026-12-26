"""Independently launch Auto from the headless binary and the keyboard."""
import fcntl
import json
import os
from pathlib import Path
import signal
import struct
import subprocess
import tempfile
import termios
import time

from terminal import exercise, receive, painted, screens

ui = Path("target/debug/mdbench").resolve()
headless = Path(os.environ["MDBENCH_HEADLESS"]).resolve()
assert headless != ui and headless.is_file()


def cli(env, *args):
    response = subprocess.check_output(
        [headless, *args, "--json"], cwd=work, env=env, stdin=subprocess.DEVNULL,
    )
    return json.loads(response)


def saved(env, number):
    view = cli(env, "show", str(number))["data"]
    result = {k: view[k] for k in (
        "grading_policy", "policy", "tests", "trials", "average", "status", "measurements",
    )}
    result.update({k: view["run"][k] for k in ("suite", "skill", "settings", "simulated")})
    assert result["simulated"] and result["tests"] == {"observed": 10, "planned": 10}
    assert (result["skill"] is None) == (number == 2)
    cases = {}
    for index in range(len(view["cases"])):
        detail = cli(env, "show", str(number), "--case", str(index + 1))["data"]
        row = detail["cases"][index]
        trial, = row["trials"]
        attempt, = trial["attempts"]
        grade = attempt["outcome"]["grade"]
        assert len(grade["checks"]) == 6 and trial["score"] == grade["score"]
        assert attempt["output"]["text"]
        cases[row["id"]] = (row["average"], trial["score"], grade, attempt["output"]["text"])
    assert len(cases) == 10
    return result, list(cases.items())


def keyboard(master, proc, root, env):
    def press(key, marker):
        os.write(master, key)
        receive(master, proc, marker)

    def resize(width, height, marker):
        screens[master] = [[" "] * width for _ in range(height)]
        fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
        proc.send_signal(signal.SIGWINCH)
        receive(master, proc, marker)
        assert marker in painted(master, b"")

    press(b"\r", b"Simulation")
    press(b"\x1b[B", b">  02")
    resize(40, 16, b">  02")
    resize(39, 15, b"Resize to 40 x 16")
    resize(80, 24, b">  02")
    press(b"c", b"R Run")
    press(b"r", b"Cancel")
    press(b"\x1b[F", b"Approve")
    press(b"\t", b">  Approve")
    press(b"\r", b"Average")
    for number in (1, 2):
        assert saved(env, number) == saved(other, number), number
    press(b"\x1b", b"mdBench")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        base = Path(directory).resolve()
        work = base / "work"
        work.mkdir(mode=0o700)
        skill = work / "SKILL.md"
        skill.write_text("Maintain the CLI.")
        history = base / "history"
        other = dict(HOME=str(base), MDBENCH_HOME=str(history))
        plan = cli(other, "plan", "--skill", skill, "--compare-without-skill")["ids"]["plan"]
        policy = cli(other, "grant", "template", plan)["data"]["policy"]
        policy["expires"] = int(time.time()) + 3600
        operator = history / "operator"
        operator.mkdir(mode=0o700)
        file = operator / "review.json"
        file.write_text(json.dumps(policy))
        file.chmod(0o600)
        grant = cli(other, "grant", "apply", "--file", file)["ids"]["grant"]
        cli(other, "run", plan, "--approve", plan, "--grant", grant, "--request", "cli-pair")
        exercise([ui, skill], b"q", b"New evaluation", workflow=keyboard)
        print("Both saved pairs agree across 20 answers, 120 checks and two averages.")
