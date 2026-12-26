"""Saved reports, no installed packs and no automatic work."""
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile

from terminal import exercise, receive, painted


def inspect(master, proc, root, env):
    def press(key, marker):
        os.write(master, key)
        receive(master, proc, marker)

    enter, esc = b"\r", b"\x1b"
    press(enter, b"12/86 selected")
    press(enter, b"quality")
    assert b"latency" in painted(master, b"")
    press(esc, b"10/12 trials")
    press(b"i", b"Answers withheld by source")
    press(esc, b"Read only")
    press(b"r", b"Rerun and regrade unavailable")
    press(esc, b"10/12 trials")
    press(b"\x1b[F", b">  14  latency")
    press(enter, b"Direction  Unknown")
    press(esc, b"Read only")
    press(b"\x1b[A", b">  13  quality")
    press(b"\x1b[A", b">  12  test-12")
    press(enter, b"verifier error")
    press(esc, b"Read only")
    press(b"\x1b[A", b">  11  test-11")
    press(enter, b"timeout")
    press(esc, b"Read only")
    press(b"c", b"Compare")
    press(b"\t", b"Enter Why")
    press(enter, b"Unavailable")
    press(esc, b"Compare")
    press(esc, b"Read only")
    press(b"m", b"New evaluation")


if __name__ == "__main__":
    binary = Path("target/debug/mdbench").resolve()
    with tempfile.TemporaryDirectory() as d:
        history = Path(d).resolve() / "history"
        for _ in range(2):
            subprocess.check_output([binary, "import", "tests/fixtures/reports/subset.json"],
                                    env=dict(MDBENCH_HOME=str(history)))
        exercise([binary], b"q", b"Imported", str(history), inspect)
        with sqlite3.connect(history / "history.db") as db:
            for table in ("stage_attempts", "requests", "runs", "active_packs", "stage_grants"):
                assert db.execute("SELECT count(*) FROM " + table).fetchone()[0] == 0
