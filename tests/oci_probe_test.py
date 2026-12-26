"""Rehearse command selection, ownership and cleanup without invoking an engine."""
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
import json
import subprocess
import unittest
import oci_probe


CID = "f" * 64
FOREIGN = "e" * 64
IMAGE = oci_probe.IMAGE


def created(args):
    mount = args[args.index("--mount") + 1]
    source = mount.split("src=")[1].split(",")[0]
    nonce = args[args.index("--label") + 1].split("=")[1]
    return dict(
        Id=CID, Image=IMAGE, Name="/" + args[args.index("--name") + 1],
        Path=oci_probe.PYTHON, Args=args[-4:], State=dict(Status="created", Running=True),
        Config=dict(User="65534:65534", Labels={"mdbench.probe": nonce},
                    Healthcheck={"Test": ["NONE"]}),
        Mounts=[dict(Type="bind", Source=source, Destination="/probe.txt", RW=False)],
        HostConfig=dict(RestartPolicy=dict(Name="no"), AutoRemove=False, Privileged=False, ReadonlyRootfs=True, CapDrop=["ALL"],
                        SecurityOpt=["no-new-privileges"], NetworkMode="none", IpcMode="none",
                        PidMode="", UTSMode="", UsernsMode="", CgroupnsMode="private", Tmpfs={"/tmp": oci_probe.TMPFS},
                        PidsLimit=16, Memory=67108864, MemorySwap=67108864, NanoCpus=500000000),
    )


class Probe(unittest.TestCase):
    def run_probe(self, host="linux trusted 2", image=IMAGE, fail=None, change=None,
                  drift_at=1, change_engine_at=None, returned=CID, residual=False, duplicate=False,
                  rootless=True):
        self.calls = []
        self.containers = {FOREIGN}
        inspections = 0
        host_checks = 0

        def fake(command, **kwargs):
            nonlocal inspections, host_checks
            self.assertEqual(command[1:3], ["--host", "unix:///local.sock"])
            args = command[3:]
            op = args[0]
            self.calls.append(args)
            if op == "create":
                self.record = created(args)
                self.containers.add(CID)
                compile(args[-1], "inert", "exec")
            if fail == op or (isinstance(fail, tuple) and op in fail):
                raise subprocess.TimeoutExpired(op, 10)
            if op == "info":
                host_checks += 1
            if op == "container":
                self.assertEqual(args[1:], ["inspect", CID])
                inspections += 1
                if change and inspections == drift_at:
                    change(self.record)
                records = [self.record]
                if duplicate:
                    records.append(dict(self.record, Id=FOREIGN))
                return SimpleNamespace(stdout=json.dumps(records))
            if op == "rm":
                self.assertEqual(args, ["rm", "--force", CID])
                if not residual:
                    self.containers.remove(CID)
            if op == "ps":
                self.assertEqual(args[-1], "id=" + CID)
            security = ["name=seccomp,profile=builtin", "name=cgroupns"]
            if rootless:
                security.append("name=rootless")
            info = dict(ID="different" if host_checks == change_engine_at else host.split()[1],
                        OSType="linux", CgroupVersion="2", Architecture="x86_64",
                        CgroupDriver="systemd", ServerVersion="29.1.3", SecurityOptions=security)
            outputs = dict(info=json.dumps(info),
                           image=json.dumps([dict(Id=image, Os="linux", Config={},
                                                  Architecture="amd64", Descriptor=dict(digest=image))]),
                           ps=CID if CID in self.containers else "", create=returned,
                           logs="isolated", wait="137")
            return SimpleNamespace(stdout=outputs.get(op, ""))

        with patch.object(Path, "is_socket", return_value=True), \
                patch.object(oci_probe.subprocess, "run", side_effect=fake), patch("builtins.print"):
            oci_probe.probe(Path(__file__).resolve(), Path("/local.sock"), "trusted", image)

    @property
    def operations(self):
        return [c[0] for c in self.calls]

    def test_refuse_tags_and_changed_host(self):
        with self.assertRaises(RuntimeError):
            self.run_probe(image="unapproved:latest")
        self.assertEqual(self.calls, [])
        with self.assertRaisesRegex(RuntimeError, "Unqualified image"):
            self.run_probe(image="sha256:" + "b" * 64)
        with self.assertRaisesRegex(RuntimeError, "engine"):
            self.run_probe(rootless=False)
        self.assertNotIn("create", self.operations)
        with self.assertRaises(RuntimeError):
            self.run_probe(host="linux different 2")
        self.assertEqual(self.operations, ["info"])

    def test_command_and_cleanup(self):
        self.run_probe()
        create, = [c for c in self.calls if c[0] == "create"]
        for flag in ("--pull=never", "--read-only", "--network=none", "--user=65534:65534",
                     "--cap-drop=ALL", "--pids-limit=16", "--memory=64m", "--cpus=0.5",
                     "--no-healthcheck", "--cgroupns=private"):
            self.assertIn(flag, create)
        self.assertEqual(create.count("--mount"), 1)
        self.assertTrue(create[create.index("--mount") + 1].endswith(",dst=/probe.txt,readonly"))
        self.assertEqual(self.operations.count("container"), 3)
        self.assertIn("kill", self.operations)
        self.assertEqual(self.containers, {FOREIGN})

    def test_ambiguous_create_never_removes_a_label_match(self):
        for kwargs in (dict(returned=""), dict(returned=CID[:12]), dict(returned=CID+"\n"+FOREIGN),
                       dict(fail="create")):
            with self.subTest(kwargs=kwargs), self.assertRaisesRegex(RuntimeError, "Inspect manually"):
                self.run_probe(**kwargs)
            self.assertNotIn("start", self.operations)
            self.assertNotIn("rm", self.operations)

    def test_identity_changes_before_start_kill_or_removal(self):
        for change in (lambda r: r.update(Id=FOREIGN), lambda r: r.update(Image="other"),
                       lambda r: r.update(Name="other"), lambda r: r["Config"].update(Labels={}),
                       lambda r: r["Mounts"][0].update(Source="/different")):
            for index, action in enumerate(("start", "kill", "rm"), 1):
                with self.subTest(index=index), self.assertRaisesRegex(RuntimeError, "Ownership"):
                    self.run_probe(change=change, drift_at=index)
                self.assertNotIn(action, self.operations)
                self.assertNotIn("rm", self.operations)
        for index, action in enumerate(("create", "start", "kill", "rm"), 2):
            with self.assertRaisesRegex(RuntimeError, "engine"):
                self.run_probe(change_engine_at=index)
            self.assertNotIn(action, self.operations)
            self.assertNotIn("rm", self.operations)

    def test_duplicate_inspection_is_ambiguous(self):
        with self.assertRaisesRegex(RuntimeError, "Ambiguous inspection"):
            self.run_probe(duplicate=True)
        self.assertNotIn("start", self.operations)
        self.assertEqual(self.containers, {FOREIGN, CID})

    def test_cleanup_error_preserves_original_failure(self):
        with self.assertRaises(subprocess.TimeoutExpired) as error:
            self.run_probe(fail=("start", "rm"))
        self.assertEqual(error.exception.cmd, "rm")
        self.assertEqual(error.exception.__context__.cmd, "start")
        self.assertEqual(self.containers, {FOREIGN, CID})

    def test_unsafe_configuration_is_removed_before_start(self):
        bad = [
            lambda r: r["Config"].update(User="0"),
            lambda r: r["Config"].update(Env=["EXTRA=unreviewed"]),
            lambda r: r["State"].update(Status="running"),
            lambda r: r["Config"].update(Healthcheck={"Test": ["CMD", "extra"]}),
            lambda r: r["Mounts"].append(dict(Type="volume")),
            lambda r: r["Mounts"][0].update(RW=True),
            lambda r: r.update(Args=["-c", "other"]),
        ]
        for key, value in [("Privileged", True), ("ReadonlyRootfs", False), ("CapAdd", ["ALL"]),
                           ("CgroupnsMode", "host"), ("NetworkMode", "host"), ("Devices", [1]), ("PidMode", "host"),
                           ("IpcMode", "host"), ("SecurityOpt", []), ("Tmpfs", {"/tmp": "exec"}),
                           ("NanoCpus", 0), ("Memory", "67108864"), ("MemorySwap", 134217728),
                           ("PidsLimit", None)]:
            bad.append(lambda r, k=key, v=value: r["HostConfig"].update({k: v}))
        for change in bad:
            with self.subTest(change=change), self.assertRaises(RuntimeError):
                self.run_probe(change=change)
            self.assertNotIn("start", self.operations)
            self.assertEqual(self.containers, {FOREIGN})

    def test_interrupted_operations_and_incomplete_cleanup(self):
        for stage in ("start", "logs", "kill", "wait", "container", "rm"):
            with self.subTest(stage=stage), self.assertRaises(subprocess.TimeoutExpired):
                self.run_probe(fail=stage)
            self.assertIn(FOREIGN, self.containers)
            self.assertEqual(CID in self.containers, stage in ("container", "rm"))
        with self.assertRaisesRegex(RuntimeError, "Cleanup incomplete"):
            self.run_probe(residual=True)


if __name__ == "__main__":
    unittest.main()
