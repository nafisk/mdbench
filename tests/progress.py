"""Drive stop, status check and recovery in an isolated local terminal."""
from pathlib import Path
import json
import os
import sqlite3
import tempfile
from terminal import exercise, receive, wait_for

binary = Path("target/debug/mdbench").resolve()
frame = b"\x1b[?2026h"


def workflow(master, proc, root, env):
    def key(value, marker=frame):
        os.write(master, value)
        return receive(master, proc, marker)

    def confirm():
        key(b"\t", b"> ")
        key(b"\r", b"Average")

    db = sqlite3.connect(root / "history/history.db", isolation_level=None)
    try:
        key(b"\r", b"Simulation")
        key(b"s", b"W Workers")
        key(b"w", b"Workers")
        key(b"\x7f\x7f\x7f\x7f1", b"1")
        key(b"\r", b"R Run")
        key(b"r", b"Cancel")
        key(b"\x1b[F", b"Approve and run")
        key(b"\t")
        key(b"\r", b"Esc Stop")
        wait_for(lambda: db.execute("SELECT count(*) FROM trial_grades").fetchone()[0],
                 "No trial grade committed")
        db.execute("BEGIN IMMEDIATE")
        try:
            # The UI and its WAL reader must still accept keyboard commands.
            key(b"\x1b[B", b">  02")
            key(b"\r", b"Trial 1")
            key(b"e", b"[Expected]")
            key(b"a", b"Attempts")
            key(b"\x1b", b"[Expected]")
            key(b"\x1b", b">  02")
            key(b"\x1b", b"Stop and keep")
            key(b"\r", b"Esc Stop")
            if resume:
                key(b"\x1b", b"Stop and keep")
                key(b"\t", b">  Stop and save")
                os.write(master, b"\r")
            else:
                os.write(master, b"\x03")
            receive(master, proc, b"Stopping")
        finally:
            db.rollback()
        receive(master, proc, b"K Continue")
        attempt_count = "SELECT count(*) FROM stage_attempts"
        before = db.execute(attempt_count).fetchone()[0]
        key(b"z", b"Resolve deliveries")
        key(b"\r", b"K Continue")
        assert db.execute("SELECT count(*) FROM reconciliations").fetchone()[0] == 0
        key(b"z", b"Resolve deliveries")
        confirm()
        assert db.execute(attempt_count).fetchone()[0] == before
        assert db.execute("SELECT count(*) FROM reconciliations").fetchone()[0] == 1
        if resume:
            key(b"k", b"Continue saved run")
            key(b"\x1b[F", b"Continue run")
            key(b"\t", b">  Continue run")
            plan = json.loads(db.execute(
                "SELECT document FROM recovery_plans WHERE check_only=0"
            ).fetchone()[0])
            grades = "SELECT trial FROM trial_outputs JOIN trial_grades USING(job)"
            graded = set(db.execute(grades))
            expected = graded | {(s["trial"],) for s in plan["remaining"]}
            assert len(graded) < len(expected) <= 10
            key(b"\r", b"Average")
            actual = set(db.execute(grades))
            assert actual == expected, (actual, expected)
            # In-flight work without an answer may be ineligible. Never
            # resend it solely to force complete coverage.
            assert db.execute("SELECT count(*) FROM continuations").fetchone()[0] == 1
        else:
            key(b"x", b"Close partial run")
            confirm()
            assert db.execute(attempt_count).fetchone()[0] == before
            assert db.execute("SELECT count(*) FROM closed_requests").fetchone()[0] == 1
        key(b"\x1b", b"mdBench")
    finally:
        db.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as d:
        source = Path(d, "SKILL.md").resolve()
        source.write_text("Keep the CLI compatible.")
        for resume in (True, False):
            exercise([binary, source], b"q", b"New evaluation", workflow=workflow)
