"""Reject a mismatched header and a mismatched library independently."""
from pathlib import Path
import os
import subprocess
import tempfile

native = Path(os.environ["OPENTUI_LIB_DIR"])
for name in ("opentui.h", "libopentui.a"):
    with tempfile.TemporaryDirectory() as folder:
        for asset in ("opentui.h", "libopentui.a"):
            path = Path(folder, asset)
            if asset == name:
                path.write_bytes(b"wrong release")
            else:
                path.symlink_to(native / asset)
        proc = subprocess.run(
            ["cargo", "check", "--offline", "--locked", "--features", "tui"],
            env={**os.environ, "OPENTUI_LIB_DIR": folder}, capture_output=True, text=True,
        )
        assert proc.returncode and name in proc.stderr and (
            "checksum mismatch" in proc.stderr or "differs from the header" in proc.stderr
        ), proc.stderr
        print("Rejected mismatched", name)
