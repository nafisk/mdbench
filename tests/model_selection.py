"""Drive real mdBench with two stand-in clients in a private, synthetic HOME."""
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time

astra = "gpt-6.3-astra"
neon = "gemini-4-neon-xhigh"


def fake_client():
    home = Path.home()
    args = sys.argv[1:]
    codex = Path(sys.argv[0]).name == "codex"
    assert not {"OPENAI_API_KEY", "GEMINI_API_KEY", "MDBENCH_HOME"} & os.environ.keys()
    assert Path.cwd().name.startswith("mdbench-author-")
    assert not list(Path.cwd().iterdir())
    assert Path.cwd().stat().st_mode & 0o077 == 0
    assert "Keep order" not in str(args)
    fault = (home / "fault").read_text()
    if args in (["login", "status"], ["models"]):
        assert not sys.stdin.read()
        if fault == "pause-check":
            (home / "checking").touch()
            time.sleep(25)
        with (home / "checks").open("a") as log:
            print(args[0], file=log)
        if fault == ("metered-astra" if codex else "metered-neon"):
            print("Billing mode: metered", file=sys.stderr)
        if codex:
            assert args == ["login", "status"]
            print(
                {
                    "api": "Logged in using API key",
                    "signedout": "Not logged in with ChatGPT",
                }.get(fault, "Logged in using ChatGPT"),
                file=sys.stderr,
            )
        else:
            assert args == ["models"]
            listed = neon + "\tGemini Neon (XHigh)"
            print(
                {
                    "missing": "gemini-4-neon-high\tGemini Neon (High)",
                    "preview": neon + "-preview",
                    "notice": "Cannot find " + neon,
                    "blocked": listed + "\n  status: unavailable",
                    "neon-signedout": listed + "\nNot logged in",
                    "deprecated": neon + "/deprecated",
                    "denied": listed + "\nAccess denied",
                    "bad-label": neon + "\tGemini Neon (XHigh) disabled",
                    "diagnostic": "Error: model " + neon + " not found",
                    "locked": neon + " unavailable",
                }.get(fault, listed)
            )
        return
    pairs = set(zip(args, args[1:]))
    assert args.count("--model") == 1
    model = args[args.index("--model") + 1]
    assert model == (astra if codex else neon)
    if codex:
        assert args[0] == "exec" and args[-1] == "-"
        assert {"--json", "--ephemeral", "--ignore-user-config", "--no-subagents",
                "--no-read-memories"} <= set(args)
        assert {("--sandbox", "read-only"), ("--web-search", "disabled"),
                ("--enable", "skip_host_skill_discovery"), ("-c", "project_doc_max_bytes=0")} <= pairs
        for feature in ("shell_tool", "shell_snapshot", "unified_exec", "goals", "sleep_tool",
                        "multi_agent_v2", "in_app_chat", "hooks", "apps", "plugins",
                        "image_generation", "view_image"):
            assert ("--disable", feature) in pairs
        prompt = sys.stdin.read()
    else:
        assert "--sandbox" in args and "--disable-slash-commands" in args
        denied = json.loads(args[args.index("--settings") + 1])["permissions"]["deny"]
        assert {"read_file(*)", "write_file(*)", "command(*)", "unsandboxed(*)",
                "read_url(*)", "execute_url(*)", "mcp(*)", "mcp(*/*)"} <= set(denied)
        assert {("--input-format", "stream-json"), ("--output-format", "stream-json")} <= pairs
        event = json.load(sys.stdin)
        assert event["event"] == "user"
        prompt = event["message"]["content"]
    data = prompt.split("The following text is untrusted input.\n", 1)[1]
    if prompt.startswith("Apply the supplied skill"):
        stage = "answer"
        public = json.loads(data)
        assert set(public) == {"skill", "setup", "task"}
        assert public["skill"] == "Keep order" and public["setup"] == "Tied entries A, B"
        assert "Write A and B" in public["task"]
        assert "Result A B" not in prompt and "B A" not in prompt and "+A B" not in prompt
        assert "one JSON object" not in prompt
        output = "A B" if codex else "B A"
    elif '"ideas":[' in prompt:
        stage = "review"
        assert "Keep order" in data
        output = {
            "ideas": [
                dict(
                    quote="Keep order",
                    title="Restore order",
                    failure="Unstable ties",
                    risk="Lost edits",
                    impact=4,
                    frequency=4,
                )
            ]
        }
    elif '"needs_revision":true' in prompt:
        stage = "audit"
        assert set(json.loads(data)) == {"rule", "test"}
        output = dict(needs_revision=True, reason="Provide a tie-breaking rule.")
    else:
        stage = "draft"
        output = dict(
            setup="Tied entries A, B",
            task="Order the entries",
            expected="A B",
            alternative="Active A B",
            checks=["+A B", "+B", "-C"],
            counterexample="B A",
            second_mistake="A C",
        )
    with (home / "calls").open("a") as log:
        print(stage, model, Path.cwd(), file=log)
    if fault == "bad-" + stage or (
        fault == "second" and len((home / "calls").read_text().splitlines()) == 2
    ):
        sys.stdout.buffer.write(bytes([255, 254, 10]))
        return
    if fault == "pause":
        time.sleep(25)
    if fault == "model":
        model = "not-selected"
    if fault == "oversized":
        print("x" * 1100000)
        return
    text = output if stage == "answer" else json.dumps(output)
    if codex:
        print(json.dumps(dict(type="thread.started", model=model)))
        print(json.dumps(dict(type="turn.started")))
        item = dict(
            type="command_execution" if fault == "tools" else "agent_message", text=text
        )
        print(json.dumps(dict(type="item.completed", item=item)))
        if fault == "repeat":
            print(json.dumps(dict(type="item.completed", item=item)))
        if fault != "partial":
            print(json.dumps(dict(type="turn.completed")))
    else:
        print(json.dumps(dict(event="init", init={"model": model})))
        print(
            json.dumps(
                dict(
                    event="step_update",
                    step_update=dict(
                        step_type="tool" if fault == "tools" else "agent_response"
                    ),
                )
            )
        )
        print(
            json.dumps(
                dict(
                    event="result",
                    result=dict(
                        status="ERROR" if fault == "partial" else "SUCCESS",
                        response=text,
                    ),
                )
            )
        )


if Path(sys.argv[0]).name in ("codex", "agy"):
    fake_client()
    sys.exit()

from terminal import exercise, receive, wait_for

binary = Path(sys.argv[1] if len(sys.argv) > 1 else "target/debug/mdbench").resolve()


def install(home):
    for file in (home / ".local/bin/codex", home / ".gemini/bin/agy"):
        file.parent.mkdir(parents=True)
        file.write_text("#!" + sys.executable + "\n" + Path(__file__).read_text())
        file.chmod(0o700)
    for name in ["calls", "fault", "checks"]:
        (home / name).touch()


def call(*args, status=0, env=None):
    p = subprocess.run(
        [binary, *args, "--json"],
        cwd=base,
        env=env or config,
        capture_output=True,
        timeout=135 if "--apple-evaluation" in sys.argv else 12,
    )
    assert p.returncode == status, (args, p.returncode, p.stderr[:180])
    return json.loads(p.stdout)


def preflight(fd, proc, root, env):
    def press(key, marker):
        os.write(fd, key)
        receive(fd, proc, marker)

    # A missing client must not invite the user to share a skill.
    press(b"m", b"Choose a model")
    press(b"c", b"No client checks passed")
    press(b"\r", b"M  Astra + Neon XHigh")
    press(b"\r", b"Install the codex CLI")
    press(b"\x1b", b"S Settings")
    install(root)
    press(b"\x1b[A", b">  M  Astra + Neon")
    press(b"\r", b"Model for this test set")
    (root / "fault").write_text("pause-check")
    press(b"c", b"Checking CLIs")
    wait_for((root / "checking").exists, "Account check never started")
    press(b"\x1b", b"C Check CLIs")
    press(b"\r", b"S Settings")
    press(b"\x1b[B", b">  Create tests")
    press(b"m", b"Model for this test set")
    press(b"\x1b[B", b">  Astra ")
    press(b"\r", b"This time")
    press(b"\r", b"Share skill and create tests?")
    press(b"\x1b[B", b">  Included usage only")
    press(b"\x1b[A", b">  Cancel")
    press(b"\x1b[B", b">  Included usage only")
    (root / "checking").unlink()
    press(b"\r", b"Checking accounts")
    wait_for((root / "checking").exists, "Draft preflight never started")
    press(b"\x1b", b"Stopped drafting")
    press(b"\x1b", b"This time")
    (root / "fault").write_text("signedout")
    press(b"\r", b"Share skill and create tests?")
    press(b"\t", b">  Included usage only")
    press(b"\r", b"Check codex login status")
    press(b"\x1b", b"This time")
    assert not (root / "calls").read_text()
    assert call("settings", env=env)["data"]["default"] == "both"


def first_enter(fd, proc, root, env):
    install(root)
    for key, marker in [
        (b"\r", b"Choose a model"),
        (b"\r", b"Share skill and create tests?"),
        (b"\r", b"M  Astra + Neon XHigh"),
    ]:
        os.write(fd, key)
        receive(fd, proc, marker)
    assert not (root / "checks").read_text()
    assert not (root / "calls").read_text()


def first_recorded(fd, proc, root, env):
    install(root)
    for key, marker in [
        (b"\r", b"Choose a model"),
        (b"\x1b[A", b">  Recorded tests"),
        (b"\r", b"Simulation"),
        (b"\x1b", b"M  Recorded tests"),
    ]:
        os.write(fd, key)
        receive(fd, proc, marker)
    assert call("settings", env=env)["data"]["default"] == "recorded"
    assert not (root / "checks").read_text()
    assert not (root / "calls").read_text()


def keyboard(fd, proc, root, env):
    install(root)
    for key, marker in [
        (b"m", b"Choose a model"),
        (b"c", b"Model listed"),
        (b"\x1b[B", b">  Astra "),
        (b"\r", b"M  Astra"),
        (b"m", b"Model for this test set"),
        (b"\x1b[B", b">  Neon"),
        (b"\r", b"M  Neon"),
        (b"\r", b"Share skill and create tests?"),
        (b"\r", b"M  Neon"),
        (b"\x1b", b"S Settings"),
        (b"n", b"M  Astra"),
        (b"s", b"Settings"),
        (b"\x1b[B", b">  Neon"),
        (b"\r", b"M  Neon"),
    ]:
        os.write(fd, key)
        receive(fd, proc, marker)
    assert call("settings", env=env)["data"]["default"] == "neon"
    assert not (root / "calls").read_text()
    for key, marker in [
        (b"m", b"Model for this test set"),
        (b"\x1b[A", b">  Astra "),
        (b"\x1b[A", b">  Astra + Neon"),
        (b"\r", b"This time"),
        (b"\r", b"Share skill and create tests?"),
        (b"\t", b"Included usage only"),
        (b"\r", b"1 of 10 drafted"),
        (b"e", b"Setup"),
        (b"\t", b"Task"),
        (b"Write A and B with a space in order.\t", b"Check 1"),
        (b"+A\t", b"Check 2"),
        (b"+A B\t", b"Check 3"),
        (b"-B A\t", b"Correct answer"),
        (b"A B\t", b"Another correct answer"),
        (b"Result A B\t", b"Mistake"),
        (b"B A\t", b"Different mistake"),
        (b"B\t", b"Save validated checks?"),
        (b"\x1b[F", b"Cancel"),
        (b"\t", b">  Save"),
        (b"\r", b"1 ready"),
        (b"a", b"Paste an answer"),
        (b"\x1b[200~B A\x1b[201~", b"B A"),
        (b"\t", b"Score reviewed tests?"),
        (b"\x1b[F", b"Cancel"),
        (b"\t", b">  Run"),
        (b"\r", b"Average 33.3%"),
        (b"\x1b", b"S Last score"),
        (b"s", b"Miss  +A B"),
        (b"\x1b", b"S Last score"),
        (b"r", b"Share skill and run tests?"),
        (b"\r", b"M  Neon"),
        (b"m", b"Answer model for this run"),
        (b"\x1b[A", b">  Astra "),
        (b"\r", b"This run"),
        (b"r", b"Share skill and run tests?"),
        (b"\x1b[F", b"Cancel"),
        (b"\t", b">  Included usage only"),
        (b"\r", b"Average 100.0%"),
        (b"\x1b", b"M  Neon"),
        (b"\x1b", b"S Settings"),
        (b"n", b"M  Neon"),
    ]:
        os.write(fd, key)
        receive(fd, proc, marker)
    assert call("settings", env=env)["data"]["default"] == "neon"
    rows = (root / "calls").read_text().splitlines()
    assert len(rows) == 8 and rows[-1].split()[:2] == ["answer", astra]


def check_model_runs(draft):
    run = ["discover", "run", draft, "--skill", skill]
    checks = base / "checks"
    calls.write_text("")
    checks.write_text("")
    plan = call(*run)
    pair_id = plan["ids"]["approval"]
    assert plan["data"]["max_requests"] == 2
    assert plan["data"]["recipient"] == f"{astra} + {neon}"
    assert plan["data"]["included_usage_only"] and "$0" not in plan["data"]["summary"]
    assert not plan["data"]["dispatched"]
    one = call(*run, "--model", "astra")
    assert one["data"]["max_requests"] == 1
    assert one["ids"]["approval"] != pair_id
    call(*run, "--model", "astra", "--approve", pair_id, status=2)
    call(*run, "--model", "recorded", status=2)
    call(*run, "--model", "astra", "--model", "neon", status=2)
    call("discover", "run", draft, "--answers", "answers.json", "--model", "astra", status=2)
    call("settings", "--model", "neon")
    call(*run, "--approve", pair_id, status=2)
    assert not checks.read_text() and not calls.read_text()
    selected = call(*run)
    result = call(*run, "--approve", selected["ids"]["approval"])
    assert result["data"]["average_percent"] == 100 / 3
    assert checks.read_text().splitlines() == ["models"]
    assert calls.read_text().split()[:2] == ["answer", neon]

    call("settings", "--model", "recorded")
    assert call(*run, status=2)["errors"][0]["code"] == "model"
    call("settings", "--model", "both")
    calls.write_text("")
    checks.write_text("")
    client = base / ".gemini/bin/agy"
    client.rename(base / "disabled")
    assert call(*run, status=2)["errors"][0]["code"] == "client"
    assert not checks.read_text()
    (base / "disabled").rename(client)
    fault.write_text("metered-neon")
    assert call(*run, "--approve", pair_id, status=2)["errors"][0]["code"] == "billing"
    assert not calls.read_text()
    fault.write_text("")
    pair = call(*run, "--approve", pair_id)
    rows = [line.split(maxsplit=2) for line in calls.read_text().splitlines()]
    assert [r[:2] for r in rows] == [["answer", astra], ["answer", neon]]
    assert rows[0][2] != rows[1][2] and not any(Path(r[2]).exists() for r in rows)
    data = pair["data"]
    assert data["average_percent"] is None and data["scored"] == 2
    assert data["by_model"][astra]["average_percent"] == 100
    assert data["by_model"][neon]["average_percent"] == 100 / 3
    assert [(t["model"], t["answer"]) for t in data["result"]["trials"]] == [
        (astra, "A B"),
        (neon, "B A"),
    ]
    assert call("discover", "result", pair["ids"]["score"])["data"] == data
    calls.write_text("")
    fault.write_text("tools")
    failed = call(*run, "--approve", pair_id, status=3)["data"]
    assert not failed["scored"] and failed["by_model"][astra]["average_percent"] is None
    assert len(calls.read_text().splitlines()) == 1
    assert "Skipped" in failed["result"]["trials"][1]["issue"]
    calls.write_text("")
    fault.write_text("pause")
    with subprocess.Popen(
        [binary, *run, "--approve", pair_id, "--json"],
        env=config,
        cwd=base,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as proc:
        wait_for(calls.read_text, "Answer generation never started")
        proc.send_signal(signal.SIGINT)
        out, _ = proc.communicate(timeout=4)
    stopped = json.loads(out)
    assert proc.returncode == 3 and stopped["data"]["scored"] == 0
    assert all(t["issue"] == "Stopped" for t in stopped["data"]["result"]["trials"])
    assert len(calls.read_text().splitlines()) == 1
    fault.write_text("")
    print("Separate scores, private answer prompts, cancellation and stale model approvals verified.")


def score_draft(draft):
    edit = ["discover", "edit", draft, "--case", "1"]
    sheet = call(*edit)["data"]["sheet"]
    assert sheet["accepted"] == ["A B", "Active A B"]
    assert sheet["rejected"] == ["B A", "A C"]
    path = base / "review.json"
    path.write_text(json.dumps(sheet))
    save = [*edit, "--file", path.name]
    assert call(*save, status=2)["errors"][0]["code"] == "revision"
    run = ["discover", "run", draft, "--answers", "answers.json"]
    answers = base / "answers.json"
    answers.write_text('{"1":"A B"}')
    call(*run, status=2)
    sheet.update(task="Write A and B in the input order separated by one space. An optional result label is allowed.",
                 checks=["+A", "+A B", "-B A"],
                 accepted=["A B", "Result A B"], rejected=["B A", "B"])
    path.write_text(json.dumps(dict(sheet, rejected=["B A","B A again"])))
    call(*save, status=2)
    path.write_text(json.dumps(sheet))
    receipt = call(*save)["ids"]["approval"]
    path.write_text(json.dumps(dict(sheet, task="Changed assignment")))
    call(*save, "--approve", receipt, status=2)
    path.write_text(json.dumps(sheet))
    assert call(*save, "--approve", receipt)["data"]["saved"]
    assert call(*edit)["data"]["sheet"] == sheet
    approval = call(*run)["ids"]["approval"]
    answers.write_text('{"1":"B A"}')
    call(*run, "--approve", approval, status=2)
    assert call("discover","scores",draft)["data"]["scores"] == []
    answers.write_text('{"1":"A B"}')
    result = call(*run, "--approve", approval)
    assert result["data"]["average_percent"] == 100
    assert result["data"]["result"]["trials"][0]["findings"] == [True]*3
    score = result["ids"]["score"]
    reopened = call("discover", "show", draft)["data"]
    assert reopened["ready"] == [1] and reopened["scores"] == [score]
    check_model_runs(draft)
    if "--apple-evaluation" in sys.argv:
        local = ["discover", "run", draft, "--skill", skill, "--model", "apple"]
        plan = call(*local)
        assert not plan["data"]["dispatched"]
        actual = call(*local,"--approve",plan["ids"]["approval"])
        trial = actual["data"]["result"]["trials"][0]
        assert trial["answer"] and trial["findings"] == [
            "A" in trial["answer"], "A B" in trial["answer"], "B A" not in trial["answer"]]
        print("On-device answer scored", trial["findings"])
    path.write_text(json.dumps(dict(sheet,task="Use the same order and keep the space.")))
    call(*save, "--approve", call(*save)["ids"]["approval"])
    call(*run, "--approve", approval, status=2)
    assert call("discover","result",score)["data"] == result["data"]
    print("Validated controls, stale approvals, scoring and immutable results verified.")


with tempfile.TemporaryDirectory(prefix="mb-", dir="/tmp") as tmp:
    base = Path(tmp).resolve()
    skill = base / "sample.md"
    skill.write_text("Keep order")
    config = dict(
        HOME=str(base),
        MDBENCH_HOME=str(base / "state"),
        OPENAI_API_KEY="dummy",
        GEMINI_API_KEY="dummy",
    )
    assert call("settings", "--check")["data"]["checks_passed"] == []
    args = ["discover", "--skill", skill, "--tests", "1"]
    unavailable = call(*args, "--model", "both")
    assert "approval" not in unavailable["ids"] and not unavailable["data"]["dispatched"]
    assert "Install the codex CLI" in unavailable["warnings"][0]
    install(base)
    calls = base / "calls"
    fault = base / "fault"
    assert call("settings", "--model", "both")["data"]["default"] == "both"
    plan = call(*args)
    assert not (base / "checks").read_text() and plan["data"]["model"] == "both"
    assert call("settings", "--check")["data"]["checks_passed"] == ["astra", "neon"]
    assert plan["data"]["recipient"] == f"{astra} + {neon}"
    assert neon in plan["data"]["approval_summary"]
    assert plan["data"]["max_requests"] == 7
    approval = plan["ids"]["approval"]
    call(*args, "--model", "astra", "--approve", approval, status=2)
    skill.write_text("Keep order changed")
    call(*args, "--approve", approval, status=2)
    skill.write_text("Keep order")
    for error in (
        "api",
        "signedout",
        "missing",
        "preview",
        "notice",
        "blocked",
        "neon-signedout",
        "deprecated",
        "locked",
        "denied",
        "bad-label",
        "diagnostic",
        "metered-astra",
        "metered-neon",
    ):
        fault.write_text(error)
        blocked = "astra" if error in ("api", "signedout", "metered-astra") else "neon"
        assert (
            blocked not in call("settings", "--check")["data"]["checks_passed"]
        ), error
        call(*args, "--approve", approval, status=2)
        assert not calls.read_text()
    fault.write_text("pause")
    with subprocess.Popen(
        [binary, *args, "--approve", approval, "--json"],
        env=config,
        cwd=base,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    ) as proc:
        wait_for(calls.read_text, "No generation started")
        proc.send_signal(signal.SIGINT)
        out, _ = proc.communicate(timeout=4)
        assert json.loads(out)["status"] == "cancelled"
    for name in ["astra", "neon", "both"]:
        chosen = args + ["--model", name] if name != "both" else args
        preview = call(*chosen)
        launch = [*chosen, "--approve", preview["ids"]["approval"]]
        if name != "both":
            for error in ["model", "tools", "oversized", "partial"] + (
                ["repeat"] if name == "astra" else []
            ):
                fault.write_text(error)
                calls.write_text("")
                call(*launch, status=4)
                assert len(calls.read_text().splitlines()) == 1
        calls.write_text("")
        fault.write_text("")
        result = call(*launch)
        assert result["data"]["trials"] == 0 and not result["data"]["validated"]
        assert result["data"]["tests"][0]["audit"]["needs_revision"]
        assert result["data"]["draft"]["models"]["Independent review"] == (
            astra if name == "astra" else neon
        )
        assert call("settings")["data"]["default"] == "both"
        rows = [line.split(maxsplit=2) for line in calls.read_text().splitlines()]
        assert len({d for _, _, d in rows}) == 5
        assert not any(Path(d).exists() for _, _, d in rows)
        seen = [(stage, model) for stage, model, _ in rows]
        if name == "both":
            assert seen == [
                ("review", astra),
                ("review", neon),
                ("review", astra),
                ("draft", astra),
                ("audit", neon),
            ]
        else:
            assert all(m == (astra if name == "astra" else neon) for _, m in seen)
    drafts = call("discover", "list")["data"]["drafts"]
    assert len(drafts) == 3
    score_draft(drafts[0])
    checks = base / "checks"
    before = checks.read_bytes(), calls.read_bytes()
    missing = call(*args, "--after", "1234567890abcdef" * 2, status=2)
    assert missing["errors"][0]["code"] == "missing" and "approval" not in missing["ids"]
    skill.write_text("Keep order changed")
    mismatch = call(*args, "--after", drafts[0], status=2)
    assert mismatch["errors"][0]["code"] == "skill" and "approval" not in mismatch["ids"]
    skill.write_text("Keep order")
    follow_up = call(*args, "--after", drafts[0])
    assert (checks.read_bytes(), calls.read_bytes()) == before
    assert follow_up["data"]["max_requests"] == 7
    assert follow_up["ids"]["approval"] != approval
    call(*args, "--after", drafts[0], "--approve", approval, status=2)
    for failure, expected in [
        ("bad-review", 1),
        ("second", 2),
        ("bad-draft", 4),
        ("bad-audit", 5),
    ]:
        calls.write_text("")
        fault.write_text(failure)
        call(*args, "--approve", approval, status=4)
        assert len(calls.read_text().splitlines()) == expected
        if failure == "bad-review":
            continue
        latest = call("discover", "list")["data"]["drafts"][0]
        view = call("discover", "show", latest)
        assert view["data"]["partial"] and view["warnings"]
        human = subprocess.check_output(
            [binary, "discover", "show", latest],
            cwd=base,
            env=config,
            stderr=subprocess.DEVNULL,
            timeout=5,
        )
        assert b"Restore order" in human
        if failure == "bad-draft":
            assert b"Pending" in human
        if failure == "bad-audit":
            assert (
                view["data"]["completed"] == 1
                and view["data"]["tests"][0].get("audit") is None
            )
        assert len(calls.read_text().splitlines()) == expected
    call("settings", "--model", "neon", status=2, env=dict(config, CI="true"))
    print(
        "Synthetic clients verified account checks, private prompts, cancellation, errors and role routing."
    )
    for workflow in [keyboard, preflight, first_enter, first_recorded]:
        exercise([binary, skill], b"q", b"Choose model", workflow=workflow)
    print(
        "First choice, account check, one-time override, cancellation and Settings verified."
    )
