"""Local review, fresh versions and a judge-only grade set on a real PTY."""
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
down = b"\x1b[B"
esc = b"\x1b"
enter = b"\r"


def simulate(master, proc, root, env):
    def press(key, marker=frame):
        os.write(master, key)
        return receive(master, proc, marker)

    def count(table):
        return db.execute("SELECT count(*) FROM " + table).fetchone()[0]

    if judged:
        original = db.execute("SELECT result FROM trial_grades").fetchall()
        press(enter, b"Average")
        press(b"g", b"Grades")
        press(b"\x1b[F", b">  Regrade")
        press(enter, b"Regrade saved answers")
        press(enter, b"Average")
        assert count("requests") == 1
        press(b"g", b"Grades")
        press(b"\x1b[F", b">  Regrade")
        press(enter, b"Regrade saved answers")
        press(b"\t", b">  Regrade")
        press(enter, b"Average")
        assert count("grade_sets") == 1
        assert count("revised_grades") == 1
        assert db.execute("SELECT count(*) FROM stage_grants WHERE execution=0 AND judging=1").fetchone()[0] == 1
        assert db.execute("SELECT count(*) FROM stage_attempts WHERE stage='execution'").fetchone()[0] == 1
        press(b"g", b"Revision 1")
        press(down, b">  Original")
        press(enter, b"Average")
        press(b"g", b"Revision 1")
        press(down, b">  Original")
        press(down, b">  Revision 1")
        press(enter, b"Average")
        assert original == db.execute("SELECT result FROM trial_grades").fetchall()
        assert count("requests") == 2
    else:
        press(down, b">  #41")
        press(enter, b"Average")
        press(b"r", b"R Run")
        press(esc, b"Average")
        press(b"v", b"New version")
        press(b"b", b"Use text")
        press(b"\x1b[200~Keep old flags and clarify defaults.\x1b[201~", b"Keep old flags")
        press(b"\t", b">  Use text")
        press(enter, b"Review version")
        press(enter, b"R Run")
        assert count("requests") == 2
        press(b"r", b"Cancel")
        press(b"\x1b[F", b"Approve and run")
        press(b"\t", b">  Approve and run")
        press(enter, b"Average")
        assert count("requests") == 3

        def view(n):
            data = subprocess.check_output([binary, "show", str(n), "--json"], env=env)
            return json.loads(data)["data"]["run"]

        assert view(42)["skill"] is None
        parent = view(41)["id"]
        assert view(43)["parent"] == parent
        press(b"c", b"Compare")
        press(down, b">  #42")
        press(enter, b"[C vs #42]")
        press(enter, b"Result")
        press(b"p", b"Prior answer  #42")
        press(esc, b"Result")
        press(esc, b"[C vs #42]")
        press(b"m", b"mdBench")
        press(enter, b"[C vs #41]")
        assert view(43)["parent"] == parent
        assert count("requests") == count("stage_grants") == 3
    press(b"m", b"mdBench")


def seed(key):
    def cli(*args, text=""):
        out = subprocess.check_output([binary, *args, "--json"], cwd=work,
                                      input=text, text=True, env=env)
        return json.loads(out)

    name = "cli-judged" if judged else "cli-maintenance"
    if workflow == simulate and key == "second":
        plan = cli("plan", "--from", "41", "--without-skill")["ids"]["plan"]
    else:
        plan = cli("plan", "--skill", "-", "--pack", name, "--tests", "1",
                   text="Keep existing flags. " + key)["ids"]["plan"]
    policy = cli("grant", "template", plan)["data"]["policy"]
    policy["expires"] = int(time.time()) + 3600
    folder = history / "operator"
    folder.mkdir(mode=0o700, exist_ok=True)
    path = folder / "scope.json"
    path.write_text(json.dumps(policy))
    path.chmod(0o600)
    grant = cli("grant", "apply", "--file", path)["ids"]["grant"]
    if key == "first":
        db.execute("INSERT INTO sqlite_sequence(name,seq) VALUES('history',40)")
    cli("run", plan, "--approve", plan, "--grant", grant, "--request", key)


def pilot(master, proc, root, env):
    def press(key, marker):
        os.write(master, key)
        receive(master, proc, marker)

    def counts():
        return tuple(db.execute("SELECT count(*) FROM " + name).fetchone()[0]
                     for name in ("requests", "stage_grants", "trial_bindings"))

    press(down, b">  #41")
    press(enter, b"P Pilot")
    press(b"p", b"Calibration pilot?")
    press(enter, b"P Pilot")
    assert counts() == (2, 2, 2)
    press(b"p", b"five trials per condition")
    press(b"\x1b[F", b"Run pilot")
    press(b"\t", b">  Run pilot")
    press(enter, b"Pilot findings")
    assert counts() == (3, 3, 12)
    press(esc, b"P Findings")
    press(b"p", b"independence unverified")
    press(esc, b"P Findings")
    press(b"m", b"New evaluation")
    press(down, b">  #43")
    press(down, b">  #42")
    press(enter, b"P Pilot")
    press(b"p", b"unmeasured")
    press(esc, b"P Pilot")
    press(b"m", b"New evaluation")
    press(b"\x1b[F", b">  #41")
    press(enter, b"P Pilot")
    press(b"p", b"inconclusive")
    press(esc, b"P Pilot")
    press(b"m", b"New evaluation")
    assert counts() == (3, 3, 12)


if __name__ == "__main__":
    for judged, workflow in ((False, simulate), (True, simulate), (False, pilot)):
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d).resolve()
            work = folder / "work"
            work.mkdir(mode=0o700)
            history = folder / "history"
            env = dict(HOME=str(folder), MDBENCH_HOME=str(history))
            subprocess.check_output([binary, "list", "--json"], cwd=work, env=env)
            db = sqlite3.connect(history / "history.db", isolation_level=None)
            try:
                seed("first")
                if not judged:
                    seed("second")
                exercise([binary], b"q", b"mdBench", str(history), workflow)
            finally:
                db.close()
