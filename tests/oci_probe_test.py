"""Rehearse command selection and cleanup without invoking an engine."""
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
import json
import unittest
import oci_probe


class Probe(unittest.TestCase):
    def run_probe(self, host="linux trusted 2", image="sha256:" + "a" * 64, fail=False):
        self.calls = []
        container = "f" * 64
        owned = []

        def fake(command, **kwargs):
            self.assertEqual(command[1:3], ["--host", "unix:///local.sock"])
            args = command[3:]
            self.calls.append(args)
            if args[0] == "create":
                owned.append(container)
                compile(args[-1], "inert", "exec")
            if args[0] == "rm":
                self.assertEqual(args[-1], container)
                owned.clear()
            if fail and args[0] == "start":
                raise RuntimeError("start failed")
            outputs = dict(info=host, image=json.dumps([dict(Id=image, Os="linux", Config={})]),
                           ps="\n".join(owned), create=container, logs="isolated", wait="137")
            return SimpleNamespace(stdout=outputs.get(args[0], ""))

        with patch.object(Path, "is_socket", return_value=True), \
                patch.object(oci_probe.subprocess, "run", side_effect=fake), patch("builtins.print"):
            oci_probe.probe(Path(__file__).resolve(), Path("/local.sock"), "trusted", image)

    def test_refuse_tags_and_changed_host(self):
        with self.assertRaises(RuntimeError):
            self.run_probe(image="unapproved:latest")
        self.assertEqual(self.calls, [])
        with self.assertRaises(RuntimeError):
            self.run_probe(host="linux different 2")
        self.assertEqual([c[0] for c in self.calls], ["info"])

    def test_command_and_cleanup(self):
        self.run_probe()
        create, = [c for c in self.calls if c[0] == "create"]
        for flag in ("--pull=never", "--read-only", "--network=none", "--user=65534:65534",
                     "--cap-drop=ALL", "--pids-limit=16", "--memory=64m", "--cpus=0.5"):
            self.assertIn(flag, create)
        self.assertEqual(create.count("--mount"), 1)
        self.assertTrue(create[create.index("--mount")+1].endswith(",dst=/probe.txt,readonly"))
        self.assertIn("kill", [c[0] for c in self.calls])
        with self.assertRaisesRegex(RuntimeError, "start failed"):
            self.run_probe(fail=True)
        self.assertEqual([c[0] for c in self.calls[-2:]], ["rm", "ps"])


if __name__ == "__main__":
    unittest.main()
