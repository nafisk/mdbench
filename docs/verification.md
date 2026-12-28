# Rehearsing a local evaluation

Start in the repository with the [locked build prerequisites](build.md).
The release rehearsal works without a terminal renderer, container engine,
model credentials or external report downloads.

```sh
unset OPENTUI_LIB_DIR
cargo test --locked --offline --no-default-features --test journey
cargo test --locked --offline --no-default-features
cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings
```

## What the offline checks establish

The bundled evaluation replays recorded answers and observations.
[Reviewed skill tests](cli.md#score-skill-tests-locally) use the
[custom criteria validator](../src/validate/custom.rs) on example answers
before saving a reviewed copy. Their scores measure literal text matches.
A passing rehearsal cannot qualify a live model or verify the facts in
a generated exercise.

[Model selection](../tests/model_selection.py) uses synthetic Codex and
Antigravity clients in a temporary home. It exercises first-run selection,
model routing, cancellation, follow-up approvals and scoring without signing
in. The paired case uses two distinct answers, verifies that each request
excludes the private controls and reopens the separate averages. The account
tests block both requests when either selected client fails its check.
The [recorded authoring test](../tests/authoring.py) opens a second
terminal with only a cancelled draft in history and verifies it can resume.

The [walkthrough](walkthrough.html) and
[flow diagram](flow.excalidraw) illustrate the evaluation process. Live
provider and isolation checks remain separate operator tasks.

[Journey](../tests/journey.rs) starts each command with a cleared environment
and a fresh private history per test. The first test tries to start without a
grant. It then creates ten tests (P1), validates them (P2) and freezes a
comparison with and without the skill (P3). Each stage has its own review
and operator grant. Repeating a request must return the original IDs. The
test compares reopened scores, tries a truncated import, checks unchanged
history and compares a byte-for-byte JSON round trip against the original.

A second test uses a local text source, a trimming function and an exact
grader with separate in-memory and SQLite sinks. The two matches out of
three retain their native unit. The Unicode mismatch is intentional.
This exercises the public record boundary. SQLite remains the application
store. A native total alone supplies no trial evidence or comparison rights.

[Runtime tests](../src/runtime/tests.rs) inject a different patch producer
after the normal reservation. A patch with no matching observation stays saved
and ungraded. [Storage tests](../src/store/tests.rs) copy a real pair into
read-only memory, remove the disk store and repeat the review, history,
inspection and comparison checks. [Judging tests](../tests/judging.rs) exercise
the separate judged pack, recovery with a zero judge allowance and a revised
grading policy. Both grade sets stay readable. A policy change prevents a delta.

## Acceptance coverage

Numbers refer to the [approved examples](../specs/rust-foundation/requirements.md#acceptance-examples).
These checks exercise different parts of the same workflow. Scores and
charges in the rehearsal are simulated.

| Examples | Headless checks | What the check establishes |
| --- | --- | --- |
| 1–2 | [Draft](../tests/draft.rs), [scheduler](../tests/scheduler.rs) | Edits survive resizing. Source limits and worker capacity are independent. |
| 3–5 | [Plan](../tests/plan.rs), [review](../tests/review.rs), [grants](../tests/grants.rs), [authoring](../tests/author_cli.rs) | Missing capabilities, changed scope or stale approval stop admission. |
| 6 | [Authoring](../tests/author_cli.rs) | Propose checks for an unfinished case and keep unrelated validation receipts. |
| 7 | Keyboard check only | The CLI has no selected row or scroll position. |
| 8 | [Scoring](../src/score.rs), [controls](../tests/pack.rs) | All 64 binary combinations enforce the bonus rule. Actual patch execution needs separate qualification. |
| 9 | [Pilot](../src/run/pilot_tests.rs), [pilot history](../tests/author_cli.rs) | Ten cases across two conditions and five repetitions give 100 trials despite a retry. Recorded samples cannot establish independence. |
| 10–11 | [Scorecard](../tests/scorecard.rs), [comparison](../src/compare/tests.rs) | Zero counts, missing grades retain coverage and a single observed grade cannot justify a full comparison. |
| 12 | [Admission](../tests/admission.rs) | Concurrent processes share the last available unit. |
| 13 | [Recovery](../src/recovery/tests.rs), [saved results](../tests/offline.rs) | Reopening cannot resend. Competing continuations cannot claim the same work. |
| 14–15 | [Replay](../tests/replay.rs), [saved results](../tests/offline.rs) | Original bytes and a fresh version keep their parent when the baseline changes. |
| 16–18 | [Reconciliation](../src/import/tests.rs), [polarity](../src/compare/tests.rs), [exports](../tests/offline.rs) | Stable IDs, controls, lower-is-better changes and partial failure details survive public interchange. |
| 19 | [Registry](../tests/registry.rs), [replay](../tests/replay.rs) | A notice follows affected forks. Previous evidence survives and a declared successor requires clearance. |

The optional [external report tests](../tests/reports.rs) in the full suite
use checked-in, attributed extracts. The journey test needs neither dataset.
The recorded adapter reads bounded saved answers and observations. It never
executes the supplied patches. A high score says nothing about a real
provider's skill use, cost controls or isolation.

## Keyboard and headless agreement

After [preparing the pinned native library](build.md), keep a separate
headless executable so both applications can run during the same test.

```sh
cargo build --locked --offline --no-default-features
export MDBENCH_HEADLESS="$PWD/target/debug/mdbench-headless"
cp target/debug/mdbench "$MDBENCH_HEADLESS"
export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"
cargo build --locked --offline --features tui
cargo test --locked --offline --features tui --bin mdbench --test cli --test journey --test offline
python3 -B tests/terminal_test.py
python3 -B tests/terminal.py
python3 -B tests/review.py
python3 -B tests/progress.py
python3 -B tests/comparison.py
python3 -B tests/authoring.py
python3 -B tests/imports.py
python3 -B tests/parity.py
```

[Parity](../tests/parity.py) evaluates the same skill in separate private
histories using Auto and the no-skill baseline. It reopens each case with the
headless binary and checks both conditions for the same suite, settings,
grading policy, selection order, coverage, 20 answers, 120 check decisions
and both averages. IDs, timestamps and randomized dispatch order belong to
each launch. The terminal starts at 80×24 in monochrome, keeps the selection
at 40×16, shows a resize notice at 39×15 and restores focus at full size.

[Draft](../src/ui/draft/tests.rs) and [setup](../src/ui/setup/tests.rs) cover
count changes, source limits, recipients, pasted shortcuts, Vim mode, hostile
control sequences and path completion. [Reader](../src/ui/reader/tests.rs)
covers example 7 by preserving the selected test, tab and scroll through a
refresh. It also checks unscored answers, attempts, hostile labels, imported
warnings, monochrome cells and small terminals. The PTY scripts above check
terminal restoration, cancellation under a writer lock, explicit recovery,
draft approval, prior answers, pilot consent and read-only reports.
[Comparison](../tests/comparison.py) verifies that #43 retains parent #41
after choosing no-skill #42 as its baseline. The pilot uses a separate pair
of skill revisions.

The table above traces all 19 examples across both builds. Most interactive
scripts run at 80×24. Below the minimum size the intended behavior is a
resize notice and preserved state. These checks do not qualify live patches,
model calls or CI.

## Provider contract

`cargo test --locked --offline --no-default-features --lib runtime::codex`
runs the [offline adapter](../src/runtime/codex.rs) against a scripted
transport. Authoring, validation, answer generation and judging accept
different final schemas. Only execution may attach the skill as instructions.
Starter instruction files and authoring source material remain data.

An active rehearsal must match the reviewed attempt ID, stage, client,
recipient, model, settings, inputs and cost reservation. Its scope is checked
before and after each transport read, including the end of the stream.
A local simulation grant cannot authorize the rehearsal. The scripted
transport knows one synthetic revision, \`fixture-2026-04-01\`. Either this
pin or the alias \`fixture\` may request it. Both need the same resolved
revision in the response for that attempt.

Validation must name the reviewed check. The judge must cover each reviewed
criterion once and quote the supplied answer. The rehearsal rejects a changed
input or a response for another attempt.

The [Codex non-interactive guide](https://developers.openai.com/codex/noninteractive/)
documents structured events, final-answer capture, output schemas and
ephemeral sessions. The rehearsal does not launch that CLI or establish
control over its configuration, effective tools, model identity or billing.
Its events are an internal test protocol. They cannot authorize a run or
settle a real charge.

## Offline isolation on Linux

The [operator probe](../tests/oci_probe.py) qualifies one session on an
approved, local rootless Docker 29.1.3 engine with systemd cgroup v2, built-in
seccomp and private cgroup namespaces. The tested Linux x86_64 image is
the official Python 3.11.18 Alpine 3.25 manifest. Its digest must match the
local image ID. Supply the socket and engine identity from the approved
host inventory. There is no installation, pull, daemon startup or fallback.

```sh
python3 -B tests/oci_probe.py --engine /usr/bin/docker \
  --socket "$SOCKET" --engine-id "$ENGINE_ID" \
  --image sha256:7daf79ce858583aa9d034191ef659bb8389b0a6e0782515dd4e91604360de332
```

The probe checks a synthetic read-only marker, UID and GID, root filesystem,
loopback-only interfaces, resource limits, a bounded temporary directory,
forced termination and removal. It checks the engine and inspects the full
returned container ID before start, kill and removal. The name, nonce label,
image and marker source must agree. Start and kill also require the expected
limits, mounts, namespaces and security settings. A missing create receipt
or lost ownership stops automatic cleanup. Inspect the named probe on the
approved engine manually in that case. A label alone never authorizes removal.

Run `python3 -B tests/oci_probe_test.py` for simulated command and failure
checks without accessing an engine. See Docker's
[container options](https://docs.docker.com/reference/cli/docker/container/run/),
[network isolation](https://docs.docker.com/engine/network/drivers/none/) and
[resource controls](https://docs.docker.com/engine/containers/resource_constraints/).
The inert probe also verifies that a neighboring file stays outside the
mount, the environment is restricted and no host Docker socket is present.
It confers no persistent capability on the CLI. Repeat the probe in the
same session as any approved offline checks.

## Isolated patch controls

The [operator test](../src/verify/qualification.rs) is opt-in. It checks the
pinned ten-case maintenance pack. No job can select a worker through the
application. Run only from a trusted checkout and a reviewed operator account.

1. On the approved Linux host, stage just [oci_probe.py](../tests/oci_probe.py)
   and [oci_worker.py](../tests/oci_worker.py) together in a fresh private
   directory. Verify both copies against the checkout. Record the initial
   container and image inventory. Use the approved local image from the
   previous section.
2. Set up a trusted, absolute executable outside the checkout for the
   coordinator. It must relay stdin and stdout unchanged to the approved
   host, forward no credentials and stop on connection loss. The remote
   command in the private directory is the following, using the operator's
   pinned engine identity and socket.

   ```sh
   umask 077
   export TMPDIR="$PWD"
   exec /usr/bin/python3 -B oci_worker.py --engine /usr/bin/docker \
     --socket "$SOCKET" --engine-id "$ENGINE_ID" \
     --image sha256:7daf79ce858583aa9d034191ef659bb8389b0a6e0782515dd4e91604360de332
   ```

3. Run from the coordinator checkout, keeping expected values on this host.

   ```sh
   MDBENCH_TEST_WORKER=/absolute/path/to/operator-transport \
     cargo test --locked --offline --no-default-features --lib \
     verify::qualification::isolated_controls -- --ignored --exact --nocapture
   ```

4. Compare the host inventories. Inspect any ownership uncertainty using
   the full ID and the probe checks above. Remove only the staging files
   and image introduced for this session once no job uses them.

The worker probes the profile on startup. It accepts up to six independent
requests at once. Each fresh container receives one read-only file with
source, entry point and one JSON input. No answer key, later input, score
or repository is mounted. Container logging is disabled and the supervisor
rejects stderr, truncated or missing data, nonzero exit, OOM, stdout over
16 KiB and execution beyond ten seconds. It validates cleanup before returning
the batch. Run `python3 -B tests/oci_worker_test.py` to check the transport
without Docker.

The coordinator applies each patch to the frozen starter and checks the
returned JSON value, including the exact expected error from each negative
control. It repeats all five conflicting-row controls with fresh containers.
The summary digest covers the pack, image, case, role, starter, patch, result,
per-input response hashes and failed checks. The operator and channel are
trusted. This digest is for comparing rehearsals and cannot grant access.

This verifies the fixed controls, including the hidden inputs. It does not
grade arbitrary solutions, extra authoring cases or structural improvements.
In particular, optional diagnostic lines on a conflict require a separate
comparison rule before scoring such a solution. Saved CLI runs still use
recorded grades. A recorded regrade with `--reverify` needs the pinned
environment at both preview and admission. A judge-only regrade can use
authenticated saved evidence.

## Local Codex client diagnostic

[The loopback test](../tests/codex_loopback.py) exercises the packaged
macOS arm64 Codex 0.180.0 executable with a synthetic Responses stream.
It runs only on explicit invocation. Use Python 3.11 or newer and the
native binary selected by the installed CLI launcher. The test checks
the binary's SHA-256 before starting a listener.

```sh
python3 -IB tests/codex_loopback.py --client "$CODEX_NATIVE_BINARY"
```

Each case starts a new process and a disposable home with a fresh dummy
credential. The sandbox permits TCP connections only to the mock's
loopback port. A second listening port must be denied. The mock accepts
one authenticated request to `/v1/responses` and refuses additional
requests. It has no provider connection or forwarding option. Only
synthetic data is used. The test checks listener closure and directory
removal for each case.

A successful diagnostic **reproduces the observed limitations**. It does
not enable a provider. See [T65 results](../specs/rust-foundation/verification.md#t65-local-mock)
for the seven cases. The client can emit a final message even when model or
schema checks should fail. Run the unguarded diagnostic first to check
that the client still exhibits the same behavior.

## Guarded loopback transport

The [Rust transport](../src/runtime/codex/transport.rs) accepts a single
zero-cost execution attempt for the pinned synthetic model. The ordinary
CLI has no route to this channel. The [operator test](../tests/codex_transport.rs)
connects the packaged client through a disposable [HTTP gateway](../tests/codex_guarded.py)
to a second mock listener. Both bind only to 127.0.0.1 and use separate
random dummy credentials. The sandbox must allow the gateway port and
deny the upstream port.

On the approved test Mac, set `CODEX_NATIVE_BINARY` to the same reviewed
executable as above and select Python 3.11 or newer.

```sh
MDBENCH_TEST_CODEX="$CODEX_NATIVE_BINARY" \
MDBENCH_TEST_PYTHON="$(command -v python3)" \
cargo test --locked --offline --no-default-features --test codex_transport \
  -- --ignored --exact guarded_packaged_client --nocapture
```

1. Rust checks the exact assignment, common and conditional instructions,
   model and schema against the review. It checks hashes of the packaged
   client's tool list, skill catalog, permissions and environment after
   replacing only the launcher's private root and UTC date. A changed
   client or catalog requires a fresh review.
2. The approved request is rebuilt from the review. Only the intended
   messages and fixed response settings go upstream. It has no tools,
   storage, prior context or streaming and allows at most 128 output
   tokens. The gateway sends at most one POST to the fixed path with
   redirects and retries disabled.
3. Rust checks the active scope before dispatch, after the reply and before
   release. It rejects non-200 status, incomplete or ambiguous output,
   tool calls, model mismatch, missing or inconsistent usage, excess
   output and schema violations. Only the verified receipt supplies
   the answer and usage for the client's event stream.

The [guarded results](../specs/rust-foundation/verification.md#t65-guarded-loopback)
cover the mock protocol. Client JSON is limited to 256 KiB and upstream
response JSON to 64 KiB. The transport checks the time allowance at
handoffs. Revocation during the bounded HTTP call discards the result.
It cannot recall a request that already reached the mock.

## Live provider qualification remains open

A provider setting can be saved for review. The CLI marks an unsupported
profile as preview only. It cannot obtain a grant, reserve a provider call
or launch even if a grant row already exists. Only pinned recorded profiles
can be approved. The nonzero amounts in ledger tests are synthetic.

The raw client still advertises a tool and follows a redirect. The
operator transport contains these behaviors in the macOS rehearsal.
The mock has no real billing, provider identity, durable reservation
or production cancellation channel. Its token counts cannot establish
a monetary ceiling. The Linux checks covered offline patch controls only.
Real credentials, provider access and a subsequent bounded real pair
require separate authorization. No live pair has run.

## Restricted process rehearsal

The macOS test is opt-in because it uses the local
[sandbox-exec utility](https://man.freebsd.org/cgi/man.cgi?manpath=macOS+27.0&query=sandbox-exec&sektion=1)
with a fixed [test profile](../tests/fixtures/restricted.sb). Run only on
the trusted test Mac. The test creates its own disposable policy and history.

```sh
cargo test --locked --offline --no-default-features --test ci -- --include-ignored
```

The tested context was macOS 27.2.1 on arm64, Darwin 27.2.0. Profile SHA-256
`eacbb8ef12419063218057589f0a99189c52bd6ef514a4094e07e49f5ed5a885`.
The operator issued a disposable local grant. The same command, policy and
working directory under the sandbox profile produced an OS permission error
without a CI flag. The ledger still held exactly one grant.

A fixed producer under the same profile could neither read nor append to the
existing policy, ledger, WAL, shared memory file or authority marker. It also
could not create a new policy or remove the marker or database.
The operator selected the plan, grant and idempotency key. The only accepted
input was a versioned JSON object naming that same plan, at most 256 bytes.
The producer had a five-second deadline. Repeating the request yielded the
same IDs and one dispatch. Other tests reject a second installation's grant
and a copy of both the original database and authority file.

## Two-host offline CI check

On 2026-12-26 the [trusted launcher](../tests/ci_pair.rs) and
[supervisor](../tests/ci_pair.py) passed on the Mac above and on a separate
x86-64 Linux host running kernel 7.0.0-48-generic and Bubblewrap 0.11.1.
The Linux supervisor ran the launcher and job in separate namespaces. Each
had private temporary storage and no network beyond loopback. The job had
a read-only temporary filesystem, no effective capabilities, and no mounted
operator history. The Mac used the pinned sandbox profile above.

To repeat with two trusted operators, use a fresh checkout of the same
revision on each approved host. Build the headless participant on each host
and use the executable path printed by Cargo for `PARTICIPANT`.

```sh
cargo test --locked --offline --no-default-features --test ci_pair --no-run
python3 -IB tests/ci_pair.py "$PARTICIPANT" target/debug/mdbench
```

Exchange only the single JSON line printed by each supervisor over a trusted
channel. Supply the other operator's line on stdin. It contains two synthetic
identifiers, the installation partition and disposable grant ID. Never send
this line to the restricted job. The supervisor sends the job's bounded
request separately. Cross-built Linux binaries can use `--built-root` and
`--built-cli` for the paths compiled into the CLI and test executable.

Each participant creates its own one-test plan, zero-cost local grant and
private ledger. Changing only the policy partition to the peer's value must
fail. Trying the peer's grant with the local plan must also fail. Both
checks precede any request, attempt or saved run. The restricted job must
fail to access the protected files, issue a grant or remove the ledger.
The operator then accepts one request for its reviewed plan. Replay must
return the same IDs with exactly one request, attempt and run.

This qualifies the two supervised offline fixtures only. It provides no
shared spending authority, general CI endpoint, live provider access or
qualification for executing patches. Treat any new host, sandbox or
permission model as unverified until independently checked.
