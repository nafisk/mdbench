"""Operator-only, per-session Linux qualification. No installation or pulls."""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import re
import secrets
import subprocess
import tempfile
import time


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


# An approved probe image needs Python 3 and a cgroup v2 filesystem.
PROBE = r"""
import os, pathlib, sys, time
P = pathlib.Path
def check(ok):
    if not ok:
        raise SystemExit(2)
check(os.geteuid() == os.getegid() == 65534)
check(sys.version_info[:3] == (3, 11, 18))
marker, sibling = P('/probe.txt').read_text().splitlines()
check(marker == 'readonly' and not P(sibling).exists())
check(not P('/unmounted').exists())
check(os.statvfs('/').f_flag & os.ST_RDONLY)
check(os.statvfs('/probe.txt').f_flag & os.ST_RDONLY)
check(set(os.listdir('/sys/class/net')) == {'lo'})
check(not P('/var/run/docker.sock').exists())
check(not P('/run/secrets').exists())
check(set(os.environ) <= {'PATH','LANG','GPG_KEY','PYTHON_VERSION','PYTHON_SHA256','HOME','HOSTNAME','LC_CTYPE'})
check(not os.access('/root/.ssh', os.R_OK))
check(not any(P(p).exists() for p in ('/run/docker.sock', '/run/user/1000/docker.sock')))
status = dict(s.split(':', 1) for s in P('/proc/self/status').read_text().splitlines())
check(status['NoNewPrivs'].strip() == '1' and status['Seccomp'].strip() == '2')
check(all(int(status[k], 16) == 0 for k in ('CapEff', 'CapPrm', 'CapBnd', 'CapAmb')))
cg = P('/sys/fs/cgroup')
check(int((cg/'pids.max').read_text()) == 16)
check(int((cg/'memory.max').read_text()) == 67108864)
check(int((cg/'memory.swap.max').read_text()) == 0)
quota, period = map(int, (cg/'cpu.max').read_text().split())
check(quota * 2 == period)
tmp = os.statvfs('/tmp')
check(0 < tmp.f_blocks * tmp.f_frsize <= 1048576)
check(all(tmp.f_flag & flag for flag in (os.ST_NODEV, os.ST_NOSUID, os.ST_NOEXEC)))
P('/tmp/ok').write_text('temporary')
for name in ('/probe.txt', '/write', '/root/forbidden'):
    try:
        with open(name, 'ab'):
            pass
    except OSError:
        continue
    raise SystemExit(3)
print('isolated', flush=True)
time.sleep(30)
"""


# Python 3.11.18 Alpine 3.25, official linux/amd64 manifest, no mutable tag.
IMAGE = "sha256:7daf79ce858583aa9d034191ef659bb8389b0a6e0782515dd4e91604360de332"
PYTHON = "/usr/local/bin/python3"
TMPFS = "rw,noexec,nosuid,nodev,size=1m,mode=1777"


def check_isolation(record, program=PROBE):
    cfg, host = record["Config"], record["HostConfig"]
    require(cfg["User"] == "65534:65534" and not cfg.get("Volumes"), "Unexpected user or volumes")
    require(cfg["Healthcheck"]["Test"] == ["NONE"], "Image health check enabled")
    require(record["Path"] == PYTHON and record["Args"] == ["-I", "-B", "-c", program],
            "Unexpected entrypoint")
    require(len(record["Mounts"]) == 1 and record["Mounts"][0]["RW"] is False,
            "Unexpected or writable mount")
    require(host["ReadonlyRootfs"] is True and host["Privileged"] is False,
            "Unexpected root filesystem or privileges")
    require(host["NetworkMode"] == "none" and host["IpcMode"] == "none"
            and host["CgroupnsMode"] == "private"
            and all(host[key] in ("", "private") for key in ("PidMode", "UTSMode", "UsernsMode")),
            "Unexpected namespace")
    require(not any(host.get(k) for k in ("CapAdd", "Devices", "DeviceRequests", "DeviceCgroupRules",
                                         "Binds", "VolumesFrom", "PortBindings", "Links")),
            "Unexpected device, mount or access")
    require(host["CapDrop"] == ["ALL"] and host["SecurityOpt"] in (
        ["no-new-privileges"], ["no-new-privileges=true"]), "Missing security controls")
    if program != PROBE:
        require(host["LogConfig"]["Type"] == "none", "Unexpected persistent logging")
    require(host["RestartPolicy"]["Name"] == "no" and host["AutoRemove"] is False,
            "Unexpected restart or removal policy")
    require(host["Tmpfs"] == {"/tmp": TMPFS}, "Unexpected temporary storage")
    for field, value in (("Memory", 67108864), ("MemorySwap", 67108864),
                         ("PidsLimit", 16), ("NanoCpus", 500000000)):
        require(type(host.get(field)) is int and host[field] == value, "Unexpected " + field)


def create_args(image, marker, name, label, program=PROBE):
    require(re.fullmatch(r"sha256:[a-f0-9]{64}", image), "Expected a local image ID")
    require(marker.is_absolute() and "," not in str(marker), "Ambiguous bind source")
    return [
        "create", "--pull=never", "--name", name, "--label", label, "--network=none",
        *(["--log-driver=none"] if program != PROBE else []),
        "--no-healthcheck", "--cgroupns=private",
        "--user=65534:65534", "--read-only", "--cap-drop=ALL",
        "--security-opt=no-new-privileges", "--pids-limit=16", "--cpus=0.5",
        "--memory=64m", "--memory-swap=64m", "--ipc=none",
        f"--tmpfs=/tmp:{TMPFS}",
        "--mount", f"type=bind,src={marker},dst=/probe.txt,readonly",
        f"--entrypoint={PYTHON}", image, "-I", "-B", "-c", program,
    ]


@contextmanager
def container(engine, socket, engine_id, image, program, payload=None):
    require(image == IMAGE, "Unqualified image")
    require(engine.is_absolute() and engine.is_file(), "Expected approved executable")
    require(socket.is_absolute() and socket.is_socket(), "Local socket unavailable")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp).resolve()
        marker = root / "input"
        sibling = root / "unmounted"
        sibling.write_text("host-only")
        marker.write_bytes(payload if payload is not None else f"readonly\n{sibling}".encode())
        marker.chmod(0o444)
        nonce = secrets.token_hex(16)
        name = "mdbench-probe-" + nonce
        create = create_args(image, marker, name, "mdbench.probe=" + nonce, program)

        command = [engine, "--host", "unix://" + str(socket)]
        options = dict(cwd=root, env={"HOME": str(root), "DOCKER_CONFIG": str(root)},
                       stdin=subprocess.DEVNULL)

        def docker(*args):
            return subprocess.run(
                [*command, *args], **options, capture_output=True, text=True,
                check=True, timeout=10,
            ).stdout.strip()

        def check_host():
            host = json.loads(docker("info", "--format", "{{json .}}"))
            expected = dict(OSType="linux", ID=engine_id, CgroupVersion="2", Architecture="x86_64",
                            CgroupDriver="systemd", ServerVersion="29.1.3")
            require(all(host.get(k) == v for k, v in expected.items())
                    and {"name=rootless", "name=seccomp,profile=builtin", "name=cgroupns"}
                    <= set(host["SecurityOptions"]), f"Unexpected engine or cgroups. Inspect {name} manually.")

        owned = False

        def inspect_owned():
            nonlocal owned
            # An interrupted or mismatched inspection invalidates any earlier receipt.
            owned = False
            check_host()
            records = json.loads(docker("container", "inspect", cid))
            require(isinstance(records, list) and len(records) == 1,
                    f"Ambiguous inspection for {name}. Inspect manually.")
            record = records[0]
            require(record["Id"] == cid and record["Name"] == "/" + name
                    and record["Image"] == image
                    and record["Config"]["Labels"].get("mdbench.probe") == nonce
                    and any(m["Type"] == "bind" and m["Source"] == str(marker)
                            and m["Destination"] == "/probe.txt" for m in record["Mounts"]),
                    f"Ownership uncertain for {name}. Manual inspection required.")
            owned = True
            return record

        def checked():
            record = inspect_owned()
            require(record["Config"].get("Env") == info["Config"].get("Env"),
                    "Unexpected environment")
            check_isolation(record, program)
            return record

        check_host()
        info, = json.loads(docker("image", "inspect", image))
        require(info["Id"] == image and info["Os"] == "linux" and info["Architecture"] == "amd64"
                and info["Descriptor"]["digest"] == image, "Unexpected image")
        require(not info["Config"].get("Volumes"), "Image adds writable volumes")
        check_host()
        try:
            cid = docker(*create)
        except subprocess.SubprocessError as exc:
            raise RuntimeError(f"Creation uncertain for {name}. Inspect manually.") from exc
        require(re.fullmatch("[a-f0-9]{64}", cid),
                f"Missing full container ID for {name}. Inspect manually.")
        try:
            require(checked()["State"]["Status"] == "created", "Unexpected initial state")
            (root / "receipt.json").write_text(json.dumps(
                dict(engine=engine_id, image=image, cid=cid, name=name, marker=str(marker))))
            yield cid, docker, checked, ([*command, "start", "--attach", cid], options)
        finally:
            if owned:
                inspect_owned()
                docker("rm", "--force", cid)
                check_host()
                require(not docker("ps", "-aq", "--no-trunc", "--filter", "id=" + cid),
                        f"Cleanup incomplete for {name}")


def probe(engine, socket, engine_id, image):
    profile = (engine, socket, engine_id, image)
    with container(*profile, PROBE) as (cid, docker, checked, _):
        docker("start", cid)
        deadline = time.monotonic() + 5
        while docker("logs", cid) != "isolated":
            require(time.monotonic() < deadline, "Probe did not confirm limits")
            time.sleep(0.1)
        require(checked()["State"]["Running"] is True, "Probe exited early")
        docker("kill", "--signal=KILL", cid)
        require(docker("wait", cid) == "137", "Unexpected termination")
    return profile


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--engine", type=Path, required=True)
    parser.add_argument("--socket", type=Path, required=True)
    parser.add_argument("--engine-id", required=True)
    parser.add_argument("--image", required=True)
    return vars(parser.parse_args())


if __name__ == "__main__":
    _, _, _, image = probe(**arguments())
    print("Probe passed for this session only.", image)
