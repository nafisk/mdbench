"""Interrupt, reopen and edit an offline authoring request through a real PTY."""
from pathlib import Path
import os
import sqlite3
import tempfile
from terminal import exercise, receive, painted, wait_for

binary = Path("target/debug/mdbench").resolve()
frame = b"\x1b[?2026h"


def reopen(master, process, root, env):
    os.write(master, b"\r")
    receive(master, process, b"K Continue")
    os.write(master, b"\x1b")
    receive(master, process, b">  Draft ")


def author(master, process, root, env):
    def press(key, until=frame):
        os.write(master, key)
        receive(master, process, until)
        return painted(master, b"")

    def query(sql):
        with sqlite3.connect(f"file:{root}/history/history.db?mode=ro", uri=True) as db:
            return db.execute(sql).fetchone()[0]

    def approve(label, until):
        press(b"\t", label)
        return press(b"\r", until)

    press(b"\r", b"G Generate")
    press(b"\x1b[B", b">  02")
    press(b"g", b"Create recorded tests?")
    assert query("SELECT count(*) FROM requests") == 0
    approve(b"Create tests", b"Saving draft")
    wait_for(lambda: query("SELECT count(*) FROM author_slots WHERE item IS NOT NULL"),
             "No draft slot committed")
    press(b"\x03", b"K Continue")
    assert query("SELECT status FROM requests") == "cancelled"
    assert query("SELECT count(*) FROM runs") == 0
    assert 0 < query("SELECT count(*) FROM author_slots WHERE item IS NULL") < 10
    press(b"\x1b", b"New evaluation")
    exercise([binary], b"q", b">  Draft ", history=env["MDBENCH_HOME"], workflow=reopen)
    press(b"\r", b"K Continue")
    press(b"k", b"Continue draft?")
    approve(b"Continue", b"V Validate")
    assert query("SELECT count(*) FROM author_slots WHERE item IS NOT NULL") == 10
    press(b"\x1b[B", b">  02")
    press(b"\r", b"Result (none)")
    press(b"\x1b", b"V Validate")
    press(b"e", b"Edit test")
    for _ in range(3):
        press(b"\t")
    press(b"\x7f")
    press(b"\t")
    press(b"\t", b"Save edit")
    screen = press(b"\r", b"P Propose")
    assert b">  02" in screen
    press(b"p", b"Propose checks?")
    screen = approve(b"Propose", b"P Review")
    assert b">  02" in screen
    press(b"p", b"Review proposed checks")
    press(b"\r", b"P Propose")
    assert query("SELECT json_array_length(item, '$.checks') FROM author_slots WHERE position=2") == 0
    assert query("SELECT count(*) FROM author_slots WHERE proposal IS NOT NULL") == 0
    press(b"p", b"Propose checks?")
    approve(b"Propose", b"P Review")
    press(b"p", b"Accept checks")
    approve(b"Accept checks", b"V Validate")
    press(b"v", b"Validate tests?")
    screen = approve(b"Validate", b"10/10 ready")
    assert b">  02" in screen
    assert query("SELECT count(*) FROM draft_controls") == 50
    assert query("SELECT count(*) FROM runs") == 0
    press(b"r", b"Approve local simulation?")
    press(b"\r", b"10/10 ready")
    assert query("SELECT count(*) FROM runs") == 0
    press(b"\x1b", b"New evaluation")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder, "SKILL.md").resolve()
        path.write_text("Preserve documented CLI behavior.")
        exercise([binary, path], b"q", b"New evaluation", workflow=author)
