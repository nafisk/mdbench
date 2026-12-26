"""Exercise the operator transport with synthetic local writers and no engine."""
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import oci_probe
import oci_worker as worker


class Transport(unittest.TestCase):
    def test_bounded_capture(self):
        def run(script, timeout=3):
            return worker.capture([sys.executable, "-IB", "-c", script],
                                  dict(stdin=subprocess.DEVNULL), timeout)
        self.assertEqual(run("print(42)"), "42\n")
        for bad in ("pass", "print(42); raise SystemExit(1)",
                    "import sys; print(42); print('error', file=sys.stderr)",
                    f"print('x' * {worker.LIMIT})"):
            with self.subTest(bad=bad), self.assertRaises(RuntimeError):
                run(bad)
        with self.assertRaisesRegex(RuntimeError, "timed out"):
            run("import time; time.sleep(10)", timeout=0.1)

    def test_request_boundary(self):
        ok = dict(source="def read(value): return value", entry="read", input=2)
        with patch.object(worker, "container") as container:
            for bad in (dict(ok, expected=2), dict(ok, entry="read()"),
                        dict(ok, source="x" * worker.LIMIT), ["unexpected"]):
                with self.assertRaises(RuntimeError):
                    worker.observe((), bad)
            container.assert_not_called()
            container.return_value.__enter__.return_value = (
                "id", None, lambda: {"State": state}, ([], {}))
            state = dict(Status="exited", ExitCode=0, OOMKilled=False, Error="")
            with patch.object(worker, "capture", return_value="2"):
                self.assertEqual(worker.observe((), ok), "2")
                program, payload = container.call_args.args
                self.assertEqual(program, worker.LAUNCH)
                self.assertEqual(json.loads(payload), ok)
                state.update(OOMKilled=True)
                with self.assertRaisesRegex(RuntimeError, "Incomplete"):
                    worker.observe((), ok)

    def test_logging_off(self):
        args = oci_probe.create_args(oci_probe.IMAGE, Path("/input"), "name",
                                     "label", worker.LAUNCH)
        self.assertIn("--log-driver=none", args)
        self.assertIn("--pull=never", args)
        self.assertEqual(args.count("--mount"), 1)
        self.assertEqual(args[-1], worker.LAUNCH)


if __name__ == "__main__":
    unittest.main()
