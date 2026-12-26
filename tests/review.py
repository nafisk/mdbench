"""Exercise real keyboard approval against an isolated zero-cost simulation."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time
from terminal import exercise, receive

binary = Path("target/debug/mdbench").resolve()
frame = b"\x1b[?2026h"


def review(master, process, root, env):
    def press(key, until=frame):
        os.write(master, key)
        return receive(master, process, until)

    def query(sql):
        with sqlite3.connect(f"file:{root}/history/history.db?mode=ro", uri=True) as db:
            return db.execute(sql).fetchone()[0]

    def counts():
        return [query("SELECT count(*) FROM " + t) for t in
                ("stage_grants", "requests", "launch_slots")]

    assert counts() == [0, 0, 0]
    press(b"\r", b"Simulation")
    press(b"\x1b[B")
    press(b"\r", b"(none)")
    press(b"e")
    press(b"\x1b")
    press(b"c")
    press(b"r", b"Cancel")
    press(b"\r")
    assert counts() == [0, 0, 0]
    plan = query("SELECT id FROM review_plans")
    if reuse:
        work = root / "trusted-operator"
        work.mkdir(mode=0o700)

        def cli(*args):
            output = subprocess.check_output([binary, *args, "--json"], env=env, cwd=work)
            return json.loads(output)

        policy = cli("grant", "template", plan)["data"]["policy"]
        policy["expires"] = int(time.time()) + 3600
        directory = root / "history/operator"
        directory.mkdir(mode=0o700)
        file = directory / "grant.json"
        file.write_text(json.dumps(policy))
        file.chmod(0o600)
        cli("grant", "apply", "--file", file)
        assert counts() == [1, 0, 0]
        press(b"r", b"Average")
    else:
        press(b"r", b"Cancel")
        press(b"\x1b[F", b"Approve")
        press(b"\t")
        press(b"\r", b"Esc Stop")
        with sqlite3.connect(root / "history/history.db") as db:
            db.execute("BEGIN IMMEDIATE")
            press(b"\t", b"Left/Right Switch")
            press(b"\x1b[C", b">None")
            press(b"\r", b"Trial 1")
            press(b"\x1b", b">  02")
        receive(master, process, b"Average")
    assert counts() == [1, 1, 20], counts()
    assert query("SELECT status FROM requests") == "complete"
    press(b"\x1b", b"mdBench")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder, "SKILL.md").resolve()
        file.write_text("Maintain the CLI.")
        for reuse in (False, True):
            exercise([binary, file], b"q", b"New evaluation", workflow=review)
