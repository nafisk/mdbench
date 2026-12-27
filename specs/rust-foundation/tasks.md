# mdBench · Rust implementation tasks

The [requirements](requirements.md) at `118cfa7` and [design](design.md) at `4a12b98` define this build. The task review and current approval state are in [state.yaml](state.yaml).

Run 43 averages 8.4, up from 8.0. Can you find which test lost four points, explain why and try a revised skill on the same ten tests? Prove that flow with a local walkthrough before building the live runner.

## Delivery rules

- Implement one task at a time. Each task gets its own branch and PR. Run its checks, review the diff and verify the merge on `main` before starting the next task. The sections group related work. **Needs** lists prerequisites. If a prerequisite outside the project is unavailable, record the blocker, leave the task unchecked and take the next independent task. No task can pass on a skipped check.
- For Rust changes, keep a focused regression test, run `cargo test --locked --no-default-features` and check formatting. For UI changes also run `cargo test --locked --features tui`. Add the exact commands, results and any limitations to `verification.md`. Link that evidence from the task and record its status in `state.yaml`. Preserve history through rollback with compatible records or a verified backup.
- Use one Rust package and small modules. **Files** names likely locations. Update module declarations, tests and lockfiles where needed. Necessary reviewed dependencies are approved. Prefer the standard library. Record purpose, source, exact resolution and removal path when adding one. Review manifest and lockfile changes before locked tests. Pin and verify native archives separately.
- Test with private temporary storage, synthetic inputs, recorded responses, fake charges and a controlled clock. Mark simulations throughout. An offline test cannot qualify live use. No credentials, paid requests or new services are authorized here. Keep provider access and runtime qualification separate from ordinary builds.

## A. Walk the UI and verify one score

Design §§1–3, 7. Get the result reader right before building execution.

- [x] **T01 · Try the complete flow** · [Verified](verification.md#t01)
  - **Needs** None · **Req** 1.1, 1.8, 5.10, 6.1, 7.2, 9.1, 9.2, 9.3
  - **Files** `docs/flow.excalidraw`, `docs/walkthrough.html`
  - Make an editable screen map and local, keyboard-driven Chrome walkthrough from the approved ASCII. Use realistic fixtures, visible focus and the same list across review, progress and scores. Include an interrupted run, failed grade, paste and version replacement.
  - **Verify** Open locally in Chrome. Rehearse a blank start, changing count, paste and Vim, comparing two conditions, #43 row 02 against #41, new version and return. Interrupt and recover. A failed judge leaves Result locked and View output available. Check monochrome at 80×24, 40×16 and the 39×15 resize notice.

- [x] **T02 · Start one Rust application** · [Verified](verification.md#t02)
  - **Needs** None · **Req** 4.1, 4.6
  - **Files** `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/lib.rs`
  - Create a dependency-free entry point and callable core. Reserve the optional `tui` feature. Route help and command errors without opening history. Give a clear install remedy when an interactive launch lacks the renderer.
  - **Verify** Run `mdbench --help` without a TTY. Reject an unknown command. Check bare and path-only launches on a headless build exit nonzero and name the interactive package or feature.

- [x] **T03 · Describe native measurements** · [Verified](verification.md#t03)
  - **Needs** T02 · **Req** 3.7, 6.5, 7.4, 7.9
  - **Files** `src/metrics.rs`
  - Carry exact values or missing observations with named units, direction, aggregation, denominators and coverage rules. Represent exact, binary, ten-point and multidimensional policies.
  - **Verify** Round-trip structured values in memory. Keep latency, success and an undeclared measure separate. Unknown polarity never implies improvement.

- [x] **T04 · Calculate the initial score** · [Verified](verification.md#t04)
  - **Needs** T03 · **Req** 3.7, 6.2, 6.3, 6.4, 6.5
  - **Files** `src/score.rs`
  - Model four required findings and two disclosed improvements. Award two points per met requirement. Unlock extras only at eight. Keep wrong, inapplicable and missing evidence distinct. Apply binary and exact policies separately.
  - **Verify** Exhaust all 64 combinations. Four met earns 8 before extras, three met with both extras earns 6. A missing required finding is unscored.

- [x] **T05 · Read a complete and a partial scorecard** · [Verified](verification.md#t05)
  - **Needs** T04 · **Req** 6.1, 6.4, 6.5, 7.8, 9.1
  - **Files** `src/results.rs`, `tests/fixtures/scorecard`
  - Project ordered rows with answers, reasons, evidence, test and trial coverage. Average valid trials per test, then scored tests equally. Round only for display, including negative ties. Apply equal weighting only to the initial rubric. Preserve native measures and their coverage.
  - **Verify** Reproduce 84/10 and 80/10. Check unequal trial counts, 0 and 8 plus one error giving 4.0, no scores showing a dash and one 10 with four timeouts showing 1/5.

## B. Select ten real tasks and freeze the work

Design §§2, 4–5. Only local files and reviewed pack data enter the plan.

- [x] **T06 · Identify exact reviewed content** · [Verified](verification.md#t06)
  - **Needs** T02 · **Req** 1.7, 2.4, 7.1
  - **Files** `src/identity.rs`, `Cargo.toml`, `Cargo.lock`
  - Define versioned canonical records, immutable content digests and opaque activity IDs. Use an approved SHA-256 implementation. Separate suite identity from skill identity and run identity.
  - **Verify** Reorder map keys, move a skill, replace bytes under the same name and reorder suite members. Only material changes affect each digest. Two identical launches have distinct run IDs.

- [x] **T07 · Capture safe skill inputs** · [Verified](verification.md#t07)
  - **Needs** T06 · **Req** 1.2, 1.3, 1.7, 5.2, 7.6
  - **Files** `src/input.rs`, `Cargo.toml`, `Cargo.lock`
  - Capture a Markdown file, a directory’s SKILL.md or multiline stdin plus explicitly reviewed files. Check permitted roots and stable file handles. Reject secrets and unsafe paths before retention. Keep no skill explicit. Share this guard with pack, draft, plan and report ingestion before any write or diagnostic.
  - **Verify** Swap a symlink mid-read, supply a pipe, conflicting paths, an empty file and a synthetic credential. Retain no unsafe bytes and preserve the prior draft. Edit the original after review and confirm the captured copy stays unchanged.

- [x] **T08 · Load a data-only pack** · [Verified](verification.md#t08)
  - **Needs** T03, T06, T07 · **Req** 2.2, 2.4, 2.5, 4.5, 4.7, 5.2, 7.6, 8.1
  - **Files** `src/pack.rs`, `tests/fixtures/packs`, `Cargo.toml`, `Cargo.lock`
  - Read bounded data manifests. Key releases by source and digest. Bind case identity to assignment, transitive assets, starter, environment and immutable image, checks, private references, verifier, metrics and policy. Record terms, upstream IDs and regression, challenge or external track. Guard all captured fields and assets including private references.
  - **Verify** Load colliding IDs from different sources. Mutate each dependency under the same tag. Only dependent cases change. Reject traversal, missing assets, executable declarations, mutable image references and unsupported versions.

- [x] **T09 · Prove the pack format on conflicting rows** · [Verified](verification.md#t09)
  - **Needs** T08 · **Req** 2.3, 3.3, 3.7, 6.3
  - **Files** `packs/cli-maintenance/conflicting-rows/`, `tests/pack.rs`
  - Author the starter, public assignment, three sources, four required checks, two attainable improvements, private variations and control patches. Add a reusable static test for every case. No candidate code runs here. Map at least nine distinct inputs per case to checks for the defect, controls, both sides of a boundary, regressions and an unseen variation.
  - **Verify** Check recorded expectations for equal winners, identical repeats and a later unique winner. Check two valid solutions and two distinct mistakes, private/public separation and the rubric. A missing control blocks fixture activation. Reject fewer than nine inputs or an omitted category without executing the patch.

- [x] **T10 · Add export flags, retry budget and partial writes** · [Verified](verification.md#t10)
  - **Needs** T09 · **Req** 2.3, 3.3, 3.7, 6.3
  - **Files** `packs/cli-maintenance/`, `tests/pack.rs`
  - Write three distinct code assignments for export flags, retry budget and partial writes. Include starters, realistic conflicting inputs, disclosed improvements, hidden variations and recorded control patches for each. Map at least nine distinct inputs per case to checks for the defect, controls, both sides of a boundary, regressions and an unseen variation.
  - **Verify** Run the static pack tests across every case. Alter one control and one public file to prove failures are attributed to the right case. Keep all submissions inert. Reject fewer than nine inputs or an omitted category without executing the patch.

- [x] **T11 · Add Unicode labels, stream resume and duplicate events** · [Verified](verification.md#t11)
  - **Needs** T10 · **Req** 2.3, 3.3, 3.7, 6.3
  - **Files** `packs/cli-maintenance/`, `tests/pack.rs`
  - Write three distinct code assignments for Unicode labels, stream resume and duplicate events. Include starters, realistic conflicting inputs, disclosed improvements, hidden variations and recorded control patches for each. Map at least nine distinct inputs per case to checks for the defect, controls, both sides of a boundary, regressions and an unseen variation.
  - **Verify** Run the static pack tests across every case. Alter one control and one public file to prove failures are attributed to the right case. Keep all submissions inert. Reject fewer than nine inputs or an omitted category without executing the patch.

- [x] **T12 · Ship a built-in CLI maintenance pack** · [Verified](verification.md#t12) · [Review fixes](verification.md#t12-follow-up)
  - **Needs** T11 · **Req** 2.2, 2.3, 3.3, 3.7, 6.3
  - **Files** `packs/cli-maintenance/`, `tests/fixtures/maintenance`
  - Complete the pack with empty input, atomic export and interrupted import. Mark all recorded findings as simulated and store examples outside public inputs. Keep a separate capability for actual patch execution. Map at least nine distinct inputs per case to checks for the defect, controls, both sides of a boundary, regressions and an unseen variation.
  - **Verify** Table-test all ten cases for distinct decisions, complete static records and private boundaries. Remove a required check from each in turn and block activation. Defer claims about executed behavior until the isolated verifier runs all controls. Reject fewer than nine inputs or an omitted category without executing the patch.

- [x] **T13 · Select and edit a draft** · [Verified](verification.md#t13)
  - **Needs** T07, T12 · **Req** 1.4, 1.5, 1.6, 1.8, 2.1, 2.2, 2.3, 2.4, 3.8, 8.1
  - **Files** `src/draft.rs`
  - Resolve Auto by compatibility and behavior coverage or offer generation. Respect explicit source, seed, splits and limits. Default to ten distinct cases, one trial and skill alone. Add, remove, replace or edit by stable ID. Preserve unchecked custom items. Label full releases, subsets and modified variants with source links and track.
  - **Verify** Use a 13-case fixture for 10 → 8 → 13 with retained edits. Check zero, invalid input, a fixed eight-case pack and an indivisible split. No substitution, duplicate, unapproved removal or change in worker count. Verify all three labels before trial one.

- [x] **T14 · Prepare an immutable suite candidate** · [Verified](verification.md#t14)
  - **Needs** T13 · **Req** 1.6, 1.8, 2.2, 2.4, 3.6, 3.8, 4.2, 4.7, 6.5
  - **Files** `src/plan.rs`, `src/draft.rs`
  - Bind revisions, public and private inputs, selection provenance including calibration or skill-informed generation, validation, metric and simulation policy. Resolve tool, environment and evidence capabilities. Separate incompatible policies. Preview does not freeze or launch.
  - **Verify** Prepare two conditions with 20 slots and one suite identity. Change the skill. Reject missing patch support, missing validation and two-check custom cases targeting the four-plus-two rubric. Offer a separate compatible suite.

## C. Run one offline evaluation from the CLI

Design §§3–7. Complete a saved evaluation with one worker and a clearly labeled recorded runner.

- [x] **T15 · Create a private local store** · [Verified](verification.md#t15)
  - **Needs** T03, T06 · **Req** 4.5, 6.5, 7.1, 7.5, 7.6
  - **Files** `src/store.rs`, `migrations/`, `Cargo.toml`, `Cargo.lock`
  - Open an owner-only local SQLite store with bounded artifacts, WAL and schema versioning. Persist related records and their history projection atomically. Keep temporary and journal files private. Use system SQLite where compatible. Include native metric and evidence records.
  - **Verify** Inject a failed write, reopen and check that no partial record became visible. Verify directory and sidecar permissions. Read while another process commits.

- [x] **T16 · Keep pinned packs and lifecycle notices** · [Verified](verification.md#t16) · [Follow-up](verification.md#t16-follow-up)
  - **Needs** T08, T13, T14, T15 · **Req** 2.2, 2.5, 2.6, 5.2, 7.6, 8.1
  - **Files** `src/pack.rs`, `src/store.rs`
  - Install, update, list and remove local packs atomically. Retain only fingerprints for assets that cannot be cached. Keep earlier pins, track forks and require explicit `replaces` links. Apply retirement and quarantine to Auto, including affected descendants.
  - **Verify** Remove one of two packs. Inspect storage for forbidden bytes. Change an uncached asset and block only its use. Reuse a tag or name and confirm it never replaces the pin. Exclude a leaking fork and allow a reviewed successor. Inject a synthetic credential through a starter. Verify rejection and absence from storage, WAL and diagnostics.

- [x] **T17 · Bind human review to a plan** · [Verified](verification.md#t17)
  - **Needs** T14, T15, T16 · **Req** 4.2, 4.3, 4.8, 5.1, 5.2, 7.6
  - **Files** `src/plan.rs`, `src/policy.rs`
  - Persist a canonical plan and SHA-256 review ID. Bind draft revision, pins, settings, limits, permissions and future projections by producer, recipient, model, fields, redaction and bytes. Estimate stage work including retries independently of the spending cap.
  - **Verify** Ten tests across two conditions with one retry allow 40 execution attempts. Adding mixed judgments can add 40 judge attempts. Preserve the cap. Changed checks, settings, recipients, revoked grants or expired scope invalidate launch. A moved source never replaces saved bytes. Inject a synthetic credential through a plan field. Verify rejection and absence from storage, WAL and diagnostics.

- [x] **T18 · Expose local review to scripts** · [Verified](verification.md#t18)
  - **Needs** T17 · **Req** 1.2, 1.4, 4.1, 4.6, 4.8, 9.4
  - **Files** `src/cli.rs`, `src/report.rs`, `Cargo.toml`, `Cargo.lock`
  - Implement `plan` and `review` with literal paths, stdin, test count, fresh `--without-skill` on a named pack and stage settings. Share a versioned JSON envelope, stderr diagnostics, inert text and exit statuses across commands.
  - **Verify** Run without a TTY. Parse stdout as exactly one JSON value. Check invalid input exits 2 and no terminal controls, credential values or prompts leak. Verify stage counts, masked fields and a no-skill preview without dispatch.

- [x] **T19 · Expose pack management and draft edits** · [Verified](verification.md#t19) · [Follow-up](verification.md#t19-follow-up)
  - **Needs** T16, T18 · **Req** 1.6, 2.5, 2.6, 4.6, 4.8, 5.2, 7.6
  - **Files** `src/cli.rs`, `src/draft.rs`, `src/store.rs`
  - Add `pack add/update/list/remove`, trusted retirement and quarantine notices, plus `draft show` and `draft edit` with expected revisions for local packs. Keep history separate from the active registry.
  - **Verify** Script a local pack install, update and removal. Record retirement and quarantine as a trusted operator. Check Auto selection, edit a subset and reject a stale edit while preserving prior cases. Inject a synthetic credential through a custom edit. Verify rejection and absence from storage, WAL and diagnostics.

- [x] **T20 · Authorize and reserve one stage** · [Verified](verification.md#t20)
  - **Needs** T17 · **Req** 5.1, 5.3, 5.8, 5.9
  - **Files** `src/policy.rs`, `src/store.rs`
  - Atomically recheck scope, revision, pins and lifecycle, claim the logical stage and reserve exact resource and charge maxima. Claims survive changes of launch key. Count confirmed, active and unresolved costs once across stages. Store owner and request key before handoff.
  - **Verify** Race two processes for a two-unit budget with one unit unresolved. Admit at most one more unit. Reject unknown tariffs, expired grants, oversized jobs and duplicate active claims.

- [x] **T21 · Control who can see each artifact** · [Verified](verification.md#t21)
  - **Needs** T15, T17, T18 · **Req** 3.1, 5.1, 6.1, 6.6, 7.6, 7.9
  - **Files** `src/evidence.rs`, `src/report.rs`
  - Define the safe capture boundary before the first answer is saved. Bind audience, kind, length, digest, completeness, job and trial. Redact before retention. Restrict derived reasons, local views and required evidence.
  - **Verify** Capture synthetic secrets, hidden inputs and an oversized patch. A display excerpt can still refer to complete evidence. Missing, changed or truncated required evidence blocks grading. Inspect stored bytes and local views.

- [x] **T22 · Execute one recorded trial** · [Verified](verification.md#t22) · [Follow-up](verification.md#t22-follow-up) · [Observations](verification.md#t22-observations)
  - **Needs** T05, T20, T21 · **Req** 4.3, 4.7, 5.2, 5.6, 5.7, 6.2
  - **Files** `src/runtime.rs`, `src/verify.rs`, `tests/fixtures/recorded`
  - Use an explicitly offline runner to return a bounded recorded deliverable in a fresh context. Check only declared typed values and fixture assertions locally. Separate private checks from inputs. Reject secrets before saving. Persist answer, evidence and outcome in stage order. Never execute fixture code. Mark recorded inputs, verifier observations and results as simulated.
  - **Verify** Run two cases with unique markers. Prove no cross-trial or private input exposure. A wrong answer can score zero. A missing artifact is unscored. Count zero judge and provider calls.

- [x] **T23 · Manage headless grants** · [Verified](verification.md#t23)
  - **Needs** T18, T20 · **Req** 4.6, 4.8, 5.1, 5.8
  - **Files** `src/cli.rs`, `src/policy.rs`
  - Add local grant apply and revoke. Check operator ownership, modes, permitted roots, stages, recipients, host partition, cap and expiry outside the checkout. Refuse untrusted CI without proven separation.
  - **Verify** Without privileges, reject invalid scopes, pack-provided grants, unsafe policy permissions and expired or revoked grants. Verify zero dispatches for unqualified CI and immediate revocation before handoff.

- [x] **T24 · Complete the first saved run** · [Verified](verification.md#t24)
  - **Needs** T19, T22, T23 · **Req** 2.6, 4.1, 4.6, 4.8, 5.1, 5.10, 6.1, 7.1, 7.5, 7.6
  - **Files** `src/cli.rs`, `src/run.rs`, `tests/offline.rs`
  - Connect `run`, `list`, `show` and request lookup. Atomically check the revision, freeze the approved suite and commit runs and planned slots before handoff. Run the simulated suite sequentially. Duplicate requests attach or return recorded IDs and status. Reject changed payloads.
  - **Verify** Race an edit with launch. Only the approved revision starts or exit 2 with zero sends. Restart without the pack, list and inspect simulation labels, redaction, saved ungraded answers, failure details and attempts. Repeating a request dispatches nothing. Check mapped exits 0, 2, 3, 4 and 130.

## D. Keep workers busy and recover interrupted runs

Design §§4, 6. Make fan-out, cancellation and uncertain charges safe before adding more work.

- [x] **T25 · Schedule ready work fairly** · [Verified](verification.md#t25)
  - **Needs** T24 · **Req** 5.3, 5.4, 5.9, 7.3
  - **Files** `src/scheduler.rs`
  - Fill and refill all permitted slots. Separate execution and assessment caps, share provider limits, rotate across cases and conditions and keep row order independent of completion. Enforce resource reservations and backoff.
  - **Verify** With eight ready jobs and two available slots keep both busy until the queue drains. Change capacity midway, exhaust an aggregate resource and check no oversubscription or busy loop.

- [x] **T26 · Settle attempts and bounded retries** · [Verified](verification.md#t26)
  - **Needs** T25 · **Req** 5.5, 5.6, 5.8, 6.4
  - **Files** `src/scheduler.rs`, `src/store.rs`
  - Classify failures by stage. Retry eligible transient failures only within frozen limits. Preserve attempts, accept one outcome and settle each receipt once. Keep ambiguous delivery reserved.
  - **Verify** Inject a dropped acknowledgment, duplicate event, malformed output, low score and transient judge failure. Retry only safe work. A repeated judge attempt uses the same saved answer.

- [x] **T27 · Stop at the handoff boundary** · [Verified](verification.md#t27)
  - **Needs** T26 · **Req** 2.6, 5.1, 5.4, 5.5, 5.9
  - **Files** `src/runtime.rs`, `src/scheduler.rs`, `src/cli.rs`, `Cargo.toml`, `Cargo.lock`
  - Serialize final lease, stop, grant and quarantine decisions. Commit a durable potentially delivered state before sending. Stop owned workers on timeout or revocation. Prioritize cancellation. Ignore late grades but settle late charges.
  - **Verify** Stop before and after handoff, quarantine an active case and force a timeout. Verify no unauthorized send, retained results and correct unresolved amounts. Ctrl+C checkpoints and returns 130.

- [x] **T28 · Recover jobs after process loss** · [Verified](verification.md#t28)
  - **Needs** T27 · **Req** 5.5, 5.8, 5.10, 7.5
  - **Files** `src/recovery.rs`, `src/store.rs`
  - Persist job owners, unique runtime labels and request handles. Require abandoned owner locks before cleanup. Reconcile proven receipts or keep uncertain work blocked. Resume only missing safe stages with renewed authority.
  - **Verify** Kill before handoff commit, after commit, after send before acknowledgment and after saving the answer. Race two different continuation keys. Keep uncertain charges reserved with zero redispatches and settle once. Reuse saved answers. A stale heartbeat cannot transfer ownership.

- [x] **T29 · Expose continuation and reconciliation** · [Verified](verification.md#t29)
  - **Needs** T23, T28 · **Req** 4.6, 4.8, 5.10, 7.1
  - **Files** `src/cli.rs`, `src/recovery.rs`
  - Add `plan --continue`, `--reconcile` and explicit `close` for partial runs. Show unresolved amounts and safe remedies. A changed plan or repetition of finalized work gets a linked run.
  - **Verify** Repeat a cancelled request and recover its exit status. Continue with a fresh request key. A status query cannot resubmit work. Closing a partial run preserves every accepted grade. Reject continuation of the closed run.

- [x] **T30 · Protect history across failures and upgrades** · [Verified](verification.md#t30) · [Follow-up](verification.md#t30-follow-up)
  - **Needs** T28 · **Req** 5.8, 7.5, 7.6
  - **Files** `src/store.rs`, `migrations/`, `tests/recovery.rs`
  - Bound checkpoints and WAL growth. Back up before migrations. Isolate damaged records and use read-only recovery on incompatible schemas or integrity failures. Restored histories confer no grants or pending dispatch rights.
  - **Verify** Inject disk full, corrupt one record and fail a migration. Reopen valid neighbors. Restore a pre-charge backup and prove it cannot recreate spend or restart a queue.

## E. Explain scores and compare like with like

Design §§1, 4, 7. Inspect evidence, replay a saved version and separate comparisons from ancestry.

- [x] **T31 · Authorize a downstream evidence projection** · [Verified](verification.md#t31)
  - **Needs** T21, T27 · **Req** 4.8, 5.1, 6.2, 7.6
  - **Files** `src/evidence.rs`, `src/policy.rs`, `src/scheduler.rs`
  - Build only the approved fields for a downstream judge. Check producer, recipient, model, scope, redaction and byte limits and persist the projection digest before transfer.
  - **Verify** Inspect the fake recipient. Changed destination, extra fields and oversized required evidence each preserve the answer and cause zero sends. Verify a valid projection against its stored digest.

- [x] **T32 · Validate mixed judgments** · [Verified](verification.md#t32)
  - **Needs** T29, T31 · **Req** 3.7, 4.3, 5.1, 5.7, 5.8, 6.2, 6.3
  - **Files** `src/judge.rs`, `src/score.rs`, `src/run.rs`, `src/store.rs`, `src/scheduler.rs`
  - Scope a fresh recorded judge to frozen criteria and permitted evidence. Validate the versioned rating schema. Implement deterministic, judged and combined rules. Record conflicts and explain gated improvements. Checkpoint deterministic findings before requesting a judge.
  - **Verify** Reject duplicate, missing, foreign or unsupported ratings. A missing prerequisite is unscored. A wrong recommendation with a correct figure earns no credit. Deterministic checks can veto and need no judge. Exhaust the judge budget and resume from the saved answer and findings. Use plan --continue and count zero repeated execution or deterministic verification.

- [x] **T33 · Keep regrades separate** · [Verified](verification.md#t33)
  - **Needs** T29, T32 · **Req** 4.2, 5.6, 6.5, 6.6, 7.4, 7.10
  - **Files** `src/grade_set.rs`, `src/cli.rs`, `src/store.rs`
  - Bind grade sets to full policy identity and immutable evidence. Add regrade planning and grade-set selection. Distinguish judge-only prerequisites from re-verification inputs. Preserve the default original. Carry each native policy and metric without conversion. Claim a grade by trial, evidence digest and canonical grading policy regardless of caller request ID.
  - **Verify** Change only the judge. A 9/10 set cannot borrow a tenth grade. An identical request reuses its grade. A missing starter blocks verifier replay with an actionable reason. Race two different request keys and repeat after a low grade. Assert one judge dispatch, one charge and one immutable grade.

- [x] **T34 · Decide when two scores can be compared** · [Verified](verification.md#t34)
  - **Needs** T05, T33 · **Req** 6.5, 7.3, 7.4, 7.7, 7.8, 7.10, 8.1
  - **Files** `src/compare.rs`, `src/cli.rs`, `src/metrics.rs`
  - Match by case IDs and complete control manifests. Require uniform grading, defined direction for improvement labels and sufficient coverage. Show signed per-case and aggregate changes, limitations and ranges. Allow in-place baseline selection with `compare`. Distinguish within-case ranges from variation across cases. Label single trials as observations.
  - **Verify** Reorder rows. Block deltas for mismatched settings, two unknown controls, missing required trials, changed successors or simulated versus measured runs. Preserve +0.4 and −4.0 on row 02 in the historical demo. Verify binary, lower-is-better latency, percentage points and unknown polarity.

- [x] **T35 · Replay a skill or replace it** · [Verified](verification.md#t35) · [Follow-up](verification.md#t35-follow-up)
  - **Needs** T24, T34 · **Req** 1.7, 1.8, 2.6, 7.1, 7.2, 7.3
  - **Files** `src/run.rs`, `src/cli.rs`
  - Add plans for rerun, new version and without skill. Reuse the suite and settings. Load saved bytes on rerun and newly reviewed bytes for replacements. Save parent and skill availability separately from verified use. Preserve historical scores with warnings and replacement notices.
  - **Verify** Move an unchanged file, then edit it. Confirm version reuse, divergent reviewed bytes and new run IDs. Require acknowledgment when the declared name changes. Missing evidence of use remains unknown. Warn before retired replay. Block quarantined replay with exit 2. Verify a fresh no-skill run.

- [x] **T36 · Launch planned comparisons** · [Verified](verification.md#t36)
  - **Needs** T25, T32, T35 · **Req** 1.8, 4.6, 5.2, 7.3, 7.7, 7.8
  - **Files** `src/compare.rs`, `src/scheduler.rs`, `src/cli.rs`, `src/plan.rs`
  - Implement `--compare-without-skill` and multiple reviewed conditions on one frozen suite. Record randomized balanced order, actual schedule and one run per condition. Withhold labels and prior outputs from judges.
  - **Verify** Check ten cases yield 20 single trials. With fixed seeds, reverse completion order and vary occupancy. Confirm stable membership, isolated conditions and no delta while either side is incomplete.

## F. Drive the same workflow in OpenTUI

Design §§1–3. Connect the approved screens to the same operations used by scripts.

- [x] **T37 · Qualify optional OpenTUI packaging** · [Verified](verification.md#t37)
  - **Needs** T02 · **Req** 4.1, 9.2, 9.4
  - **Files** `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/ui.rs`, `docs/build.md`
  - Pin the Rust crate and matching native archive by source, version and checksum. Document `OPENTUI_LIB_DIR`, notices and removal. Wire interactive dispatch and terminal restoration. Never fetch during a build.
  - **Verify** Build both variants. Verify the headless dependency graph and `otool -L` or `ldd` exclude OpenTUI. Test interactive entry, monochrome snapshots and real TTY exit, signal and panic restoration. Reject mismatched assets.

- [x] **T38 · Render the approved reader** · [Verified](verification.md#t38)
  - **Needs** T01, T05, T21, T37 · **Req** 4.1, 6.1, 6.5, 9.1, 9.2, 9.4
  - **Files** `src/ui.rs`, `src/ui/reader.rs`
  - Render simulation and native scorecards, Test, Expected and Result from read-only snapshots. Support numbered sources, layered Esc, context help and scrollable overlays defaulting to Cancel. Separate trusted controls from inert text.
  - **Verify** Test 80×24, 40×16 and 39×15 in monochrome. Preserve focus across resize. Verify wide and combining characters, terminal escapes, scroll and return from source. Check the simulation label and multiple native metrics without a fabricated /10.

- [x] **T39 · Choose a skill without launching** · [Verified](verification.md#t39)
  - **Needs** T07, T30, T35, T38 · **Req** 1.1, 1.2, 1.3, 1.7, 7.2, 7.5, 9.2, 9.3, 9.4
  - **Files** `src/ui/setup.rs`, `src/main.rs`, `src/ui/history.rs`
  - Wire bare and path-only startup, first use, newest-first history and isolated damaged records. Share prefilled path completion, inspect and paste with New version. Support Vim movement, editing and safe cancellation.
  - **Verify** Invalid, empty or forbidden files retain edits and allow paste. Inspect frozen bytes and acknowledge changed skill names. Tab to Use text without Ctrl+Enter. Paste shortcuts and escape sequences inertly. F2 keeps cursor and text. Esc leaves insert before editing. Selecting a file cannot run.

- [x] **T40 · Edit the numbered list and approve work** · [Verified](verification.md#t40)
  - **Needs** T13, T17, T23, T36, T39 · **Req** 1.4, 1.5, 1.6, 1.8, 2.1, 2.3, 3.6, 4.2, 4.8, 5.1, 9.1
  - **Files** `src/ui/draft.rs`, `src/ui/plan.rs`
  - Keep count, comparison, pack and edit controls in place. S opens stage settings, counts and limits. Review uncovered scope with Cancel selected. Create or reuse suitable grants. Keep Result locked before any score.
  - **Verify** Test edited-row shrink, eight available tasks, alternative source, skill alone, explicit absence and 20-trial preview. Decline a recipient change with zero launches. Resume with a valid grant and one launch action. Keep selection.

- [x] **T41 · Keep the list responsive under load** · [Verified](verification.md#t41)
  - **Needs** T27, T29, T40 · **Req** 5.4, 5.5, 5.10, 6.1, 9.1, 9.2
  - **Files** `src/ui/events.rs`, `src/ui/reader.rs`
  - Move store reads and dispatch off the UI thread. Coalesce progress in a bounded channel and refresh snapshots on gaps. Preserve focus and expose output, attempts, Stop, Continue and Resolve. Confirm status queries and allow closing a partial run.
  - **Verify** Flood progress during a write lock while reading Expected. Preserve row, tab and scroll. Inspect attempts and saved output with Result disabled. Test Esc stop or continue, Ctrl+C, safe resume, Resolve and closing partial work.

- [x] **T42 · Finish the comparison loop** · [Verified](verification.md#t42)
  - **Needs** T33, T34, T35, T36, T41 · **Req** 1.8, 2.6, 6.6, 7.2, 7.5, 7.10, 9.1
  - **Files** `src/ui/history.rs`, `src/ui/reader.rs`
  - Wire comparison and grade pickers, condition and trial navigation, prior answers, rerun, new version and Main. Show incompatible baselines with reasons. Distinguish local reading from fresh work. G offers regrade when evidence permits. Warn on retirement and block quarantined replay.
  - **Verify** Rehearse #41 → #43 → baseline #42 with keyboard alone. Change grade sets, switch conditions during progress and return from evidence. Assert no call on history selection. Verify grade prerequisites, lifecycle warnings, preserved scores and blocked unsafe replay.

## G. Generate difficult tests and check their quality

Design §§4–7. Extend the existing draft and scheduler. No second execution pipeline.

- [x] **T43 · Version the authoring instructions** · [Verified](verification.md#t43)
  - **Needs** T13, T17, T21 · **Req** 2.3, 2.4, 3.1, 3.2, 3.3, 3.4
  - **Files** `policies/authoring.md`, `src/author.rs`
  - Capture generator, settings and policy revisions for creation, extension and repair. Require a real deliverable, three relevant sources, three interacting rules, a resolvable conflict, boundary and preserved behavior. Flag shortcuts and renamed duplicates. Preserve skill-informed provenance outside validation inputs.
  - **Verify** Review a code starter and a conflicting writing brief. Reject example copying, three decorative sources and renamed variants. Keep withheld materials outside the assignment.

- [x] **T44 · Generate recoverable draft slots** · [Verified](verification.md#t44)
  - **Needs** T28, T43 · **Req** 1.6, 3.1, 3.6, 5.4, 5.8, 5.10
  - **Files** `src/author.rs`, `src/recovery.rs`
  - Run authorized recorded authoring through the shared job ledger. Reserve stable slots before batches, save items independently, track validation and reject late writes to revised items. Include check proposals in authoring scope.
  - **Verify** Interrupt after six of ten saved with four validated. Reopen six, request only the missing four and retain two waiting for checks. An unresolved batch remains reserved. No evaluation starts.

- [x] **T45 · Budget and isolate validation controls** · [Verified](verification.md#t45)
  - **Needs** T29, T44 · **Req** 3.1, 3.5, 3.6, 3.7, 4.3, 5.1, 5.8
  - **Files** `src/validate.rs`, `src/policy.rs`, `src/scheduler.rs`
  - Preview validation counts, cost and recipients separately. Claim each draft, slot, control, digest, policy and stage once. Exclude candidate skill bytes and candidate sessions. Record expected versus observed outcomes.
  - **Verify** Test attempts on one slot with different control IDs and identical retries. Inspect bounded inputs for skill markers. Verify an evaluation grant cannot pay for validation. Keep disagreements in draft.

- [x] **T46 · Validate patches without executing them** · [Verified](verification.md#t46)
  - **Needs** T08, T21 · **Req** 4.7, 5.2, 5.7, 6.6
  - **Files** `src/patch.rs`, `tests/patch.rs`
  - Parse bounded UTF-8 unified diffs against an allowlist of existing text files. Apply exact hunks in memory. Compare manifests. Do not run code or shell commands.
  - **Verify** Test valid and overlapping hunks, escaping links, renamed or duplicate targets, binaries, mode changes, offsets and context mismatches. A bad patch and a broken verifier have distinct outcomes.

- [x] **T47 · Validate generated code cases** · [Verified](verification.md#t47)
  - **Needs** T22, T32, T45, T46 · **Req** 3.3, 3.5, 3.7, 5.7
  - **Files** `src/validate.rs`, `tests/fixtures/code`
  - Require at least nine mapped behavioral examples, unchanged starter failure, controls, regressions, both sides of a boundary and an unseen variation. Validate two sound solutions and two different mistakes using recorded observations in offline tests.
  - **Verify** Fail an already correct starter, missing boundary, failing second valid solution, successful shortcut and two mistakes failing identically. Recorded checks cannot validate real execution-dependent work.

- [x] **T48 · Validate writing and user-defined checks** · [Verified](verification.md#t48)
  - **Needs** T32, T45 · **Req** 3.4, 3.5, 3.7, 3.8, 4.3, 5.8
  - **Files** `src/validate.rs`, `tests/fixtures/writing`, `src/author.rs`
  - Require a fresh non-author judge for semantic controls. Check reader, channel, authority, quantities and omissions. Accept reviewed custom checks or proposals only with an accepted example and counterexample per required decision. For generated writing, require two valid answers or derivations and two plausible mistakes with distinct causes. Keep the custom validation policy separate.
  - **Verify** Accept equivalent derivations. Reject ambiguous controls, an author judging its example, missing controls or a script. Keep checkless cases editable. A two-check case needs a compatible suite. Never invent four requirements and two bonuses. Reject a failed second derivation and two mistakes failing for the same reason.

- [x] **T49 · Connect draft authoring to scripts** · [Verified](verification.md#t49)
  - **Needs** T29, T36, T47, T48 · **Req** 1.6, 3.1, 3.6, 3.8, 4.2, 4.6, 4.8, 5.4
  - **Files** `src/cli.rs`, `tests/author_cli.rs`
  - Expose generation, suggested checks, validation, draft continuation and reconciliation in scripts. `plan --draft` only previews. Freeze at approved launch in the existing admission transaction.
  - **Verify** Run design §4’s P1–P3 in a headless build. Extend ten to thirteen and repair one failure under pinned instructions. Invalidate only affected checks. Race a P3 edit. No trial without exact approval and no automatic pilot.

- [x] **T50 · Review generated tests in the terminal** · [Verified](verification.md#t50)
  - **Needs** T42, T47, T48 · **Req** 1.6, 3.6, 3.8, 5.4, 9.1
  - **Files** `src/ui/draft.rs`
  - Expose creation, proposed checks, validation and recovery through the existing list. Return to the edited case after each stage.
  - **Verify** Rehearse generation with the keyboard. Cancel mid-generation, reopen Main, inspect unverified items and recover without a new evaluation. Preserve a checkless draft after declining a proposal.

## H. Preserve outside results and measure difficulty

Design §§5, 7–8. Keep native metrics and calibration separate from ordinary evaluation.

- [x] **T51 · Preserve native rewards and export safe results** · [Verified](verification.md#t51)
  - **Needs** T21, T34 · **Req** 6.5, 7.6, 7.9
  - **Files** `src/report.rs`, `src/cli.rs`, `src/store.rs`
  - Export versioned JSON and readable Markdown with provenance, coverage, comparison controls and limitations. Use only public projections, mark omissions, retain native metrics and distinguish simulated data from measured work.
  - **Verify** Export multiple rewards, separate error causes, private and oversize evidence, and simulated answers. Verify 12% to 9% is −3 percentage points and improvement requires known polarity. No leaked private fields or fabricated scores.

- [x] **T52 · Reconcile incoming measurements** · [Verified](verification.md#t52)
  - **Needs** T34, T51 · **Req** 4.4, 6.5, 7.4, 7.6, 7.9
  - **Files** `src/import.rs`, `src/metrics.rs`
  - Validate bounded offline data and reconcile membership, exclusions, trial keys, denominators and declared rounding. Separate reported and recomputed aggregates. Preserve unknown metrics with no inferred polarity. Never fetch or execute references. Apply the shared safe input guard before retention.
  - **Verify** Exercise reordered trials and retries, duplicate keys, missing IDs and contradictory totals. Keep conflicting totals readable with reasons but bar deltas, completion certification and calibration.

- [x] **T53 · Read outside results in place** · [Verified](verification.md#t53)
  - **Needs** T52 · **Req** 4.4, 7.5, 7.9, 7.10
  - **Files** `src/cli.rs`, `src/import.rs`, `src/store.rs`
  - Expose offline `import` for mdBench JSON. Dispatch by format and version. Keep each additional reader independent. Explain unavailable evidence, comparisons, regrades and reruns.
  - **Verify** Round-trip 12/86 with multiple metrics, timeout and verifier error. Verify simulation labels, omissions and aggregate conflicts survive reimport. A bad record cannot damage history or access a remote resource.

- [x] **T54 · Inspect imported metrics in the reader** · [Verified](verification.md#t54)
  - **Needs** T42, T53 · **Req** 4.4, 6.5, 7.5, 7.9, 7.10
  - **Files** `src/ui/history.rs`, `src/ui/reader.rs`
  - Open imports through local history and the baseline picker. Expose per-metric direction, coverage, omissions, unavailable evidence and blocked replay reasons.
  - **Verify** Open a 12/86 mdBench JSON subset without installed packs. Inspect multiple metrics, timeout and verifier error. Verify no network, no automatic work and no incompatible delta.

- [x] **T55 · Run a separately approved pilot** · [Verified](verification.md#t55)
  - **Needs** T36 · **Req** 5.8, 7.7, 8.2, 8.3
  - **Files** `src/calibration.rs`, `src/plan.rs`, `src/policy.rs`, `src/scheduler.rs`, `src/run.rs`, `src/store.rs`
  - Require a distinct pilot grant. Freeze target and direction. Dispatch five independent samples per condition per case, randomize order, blind judges, vary seeds and forbid answer reuse. Record guarantees and actual outcomes.
  - **Verify** Evaluation-only approval or no target blocks launch. Execute a simulated ten-case pilot including retries. Count exactly 100 planned trials. Inspect seeds, order and blinded inputs. Test both ≥8/10 and binary success = 1.

- [x] **T56 · Interpret and retain pilot findings** · [Verified](verification.md#t56)
  - **Needs** T16, T29, T55 · **Req** 2.4, 8.1, 8.2, 8.3, 8.4
  - **Files** `src/calibration.rs`, `src/cli.rs`, `src/store.rs`
  - Expose pilot plans and findings in scripts. Preserve prior findings and calibration provenance. Require human review before promotion to regression and a fresh baseline for new revisions.
  - **Verify** Check 3/5 versus 4/5, Wilson interval near 38%–96% and zero hits in both. Missing or dependent samples get no interval or flag. Change case, model, environment, skill, grading and pilot policy independently. Each shows unmeasured and retains history.

- [x] **T57 · Inspect pilot evidence in the terminal** · [Verified](verification.md#t57)
  - **Needs** T42, T56 · **Req** 8.2, 8.3, 8.4
  - **Files** `src/ui/history.rs`, `src/ui/plan.rs`
  - Offer a separate pilot preview and approval. Show observed counts, inconclusive status, interval meaning and matching previous findings.
  - **Verify** Decline a pilot without dispatch. Review a recorded pilot, switch skill snapshots and confirm prior findings never label a different version.

- [x] **T58 · Read saved BenchFlow reports** · [Verified](verification.md#t58)
  - **Needs** T53 · **Req** 4.4, 4.5, 6.5, 7.4, 7.9, 8.1
  - **Files** `src/import.rs`, `tests/fixtures/reports`
  - Add the verified versioned BenchFlow reader with permitted, sourced fixtures. Exercise the SkillsBench offer-letter task pinned in design §5. Preserve missing revisions as unknown. Reject text-only replay of its document deliverable.
  - **Verify** Compare with upstream records. Exercise repeated trials, an undeclared reward and a contradictory total. Verify each restriction survives export. Never supply the proposed pin for missing data. No representative fixture means this check stays open.

- [x] **T59 · Read saved Harbor reports** · [Verified](verification.md#t59)
  - **Needs** T53 · **Req** 4.4, 4.5, 6.5, 7.9
  - **Files** `src/import/harbor.rs`, `tests/fixtures/reports`
  - Map the independently verified Harbor format and version to the same native records. Separate retries from repeated trials and unsupported fields from genuine missing outcomes.
  - **Verify** Use a permitted fixture with two trials and a retry. Verify counts after reordering. Missing stable IDs leave inspection available without comparison. No fixture means no compatibility claim.

## I. Prove the offline release and qualify live operation separately

Design §§6, 8–9. No live profile is selectable until its own evidence is complete.

- [x] **T60 · Rehearse the offline product** · [Verified](verification.md#t60)
  - **Needs** T30, T49, T53, T56 · **Req** 4.1, 4.5, 4.6, 7.5
  - **Files** `tests/journey.rs`, `docs/verification.md`
  - Rehearse the headless acceptance cases with no renderer, OCI engine or third-party fixtures. Exercise alternate test implementations for source, storage, runner and grader. Document simulation boundaries.
  - **Verify** Run the locked headless suite in an empty data directory. Trace each applicable example through saved results, including P1–P3, JSON round-trip, calibration, grant denial and recovery. Compare history after a failed import.

- [x] **T61 · Verify the complete keyboard journey** · [Verified](verification.md#t61)
  - **Needs** T50, T54, T57, T60 · **Req** 4.1, 5.4, 6.1, 9.1, 9.2, 9.3, 9.4
  - **Files** `tests/journey.rs`, `docs/verification.md`
  - Rehearse the approved keyboard scenarios and compare stored CLI and TUI results for identical scripted inputs. Report missing evidence separately.
  - **Verify** Trace all 19 acceptance examples across the two feature builds. Check monochrome, hostile inputs, resize, saved answers, warnings and recovery at 80×24, 40×16 and 39×15.

- [x] **T62 · Exercise the candidate provider offline** · [Verified](verification.md#t62) · [Follow-up](verification.md#t62-follow-up)
  - **Needs** T29, T36, T49 · **Req** 4.2, 4.7, 5.1, 5.2, 5.8, 7.3
  - **Files** `src/runtime/codex.rs`, `docs/verification.md`
  - Drive the provider adapter through an instrumented offline transport for authoring, validation, execution and judging. Require a tool-disabled client, clean instruction manifest, stage-specific schema and per-attempt budget. Keep each live capability disabled until separately proven. Test without OCI or renderer libraries.
  - **Verify** Inject an ambient skill, changed model, tool request, redirect, extra billable call and mid-request revocation. Reject each. Confirm a client alias alone cannot establish model identity.

- [x] **T63 · Check an isolated runtime offline** · [Verified on rootless Linux](verification.md#t63-host-qualification) · [Initial checks](verification.md#t63) · [Follow-up](verification.md#t63-follow-up)
  - **Needs** T21, T27, T28 · **Req** 4.7, 5.2, 5.5, 5.7, 5.9
  - **Files** `src/runtime/oci.rs`, `tests/isolation.rs`
  - Use a preapproved local Linux OCI engine and pinned image. Probe read-only mounts, ownership, denied access, network isolation, hard resource limits and cleanup. Keep the capability disabled without proof.
  - **Verify** Run inert probes and forced termination on the selected host, either Linux Docker Engine or a Linux VM on macOS. Enable only the tested host profile. Refuse missing or changed capabilities without automatic pulls or host fallback.

- [x] **T64 · Verify bounded patches away from answers** · [Verified on HP Server](verification.md#t64-isolated-controls) · [Initial checks](verification.md#t64)
  - **Needs** T12, T33, T46, T47, T63 · **Req** 3.3, 3.7, 4.7, 5.7, 6.6
  - **Files** `src/verify.rs`, `packs/cli-maintenance/`, `tests/isolation.rs`
  - Supply one input per check to isolated candidate code, keeping private answers and the grading decision outside. Reuse this path for controls and regrades. Permit measured patch results only after actual isolated verification.
  - **Verify** For every built-in case verify the starter misses the target, two distinct correct patches satisfy it and two plausible mistakes fail differently. Run hidden variations including conflicting winners. Verify a missing environment blocks regrade. Run all nine or more mapped inputs for every case on the qualified host.

- [ ] **T65 · Qualify the live profile only with explicit permission** · [Guarded mock verified, live qualification blocked](verification.md#t65-guarded-loopback) · [Raw client](verification.md#t65-local-mock) · [Initial checks](verification.md#t65)
  - **Needs** T60, T62, T64 · **Req** 4.2, 4.7, 5.1, 5.2, 5.8, 7.3
  - **Files** `src/runtime/codex.rs`, `docs/verification.md`
  - After separate approval for the runtime, credentials and provider access, test the packaged client and approved transport against instrumented endpoints. Prove enforcement of the offline contract. Keep credentials away from candidates.
  - **Verify** Require successful isolation and cost probes, then obtain explicit approval for one bounded real pair. Record the resolved model, delivery, use or unknown and reconciled charges. Leave live support blocked if any guarantee fails.

- [x] **T66 · Qualify restricted CI separately** · [Verified on two offline hosts](verification.md#t66-two-host-check) · [Initial checks](verification.md#t66) · [Follow-up](verification.md#t66-follow-up)
  - **Needs** T23, T27 · **Req** 4.6, 4.8, 5.1, 5.8
  - **Files** `src/policy.rs`, `src/cli.rs`, `tests/ci.rs`
  - Let a trusted launcher consume bounded request data from a restricted job. Keep policy, grants and ledger beyond the job’s write access. Record the protection context that was verified.
  - **Verify** In separate OS protection contexts allow one in-scope request. Deny policy edits, grant issuance, ledger resets and cross-host allowance reuse. Keep unverified environments disabled.

## Acceptance examples

The numbers follow the [approved examples](requirements.md#acceptance-examples) in order. Use these checks during the two release rehearsals.

| Example | Decision to verify | Tasks |
| --- | --- | --- |
| 1 | Count changes preserve edits and concurrency | T13, T25, T40 |
| 2 | Eight available tasks for ten requested | T13, T40 |
| 3 | Required patch unavailable | T14, T17 |
| 4 | Unapproved recipient | T17, T18, T23 |
| 5 | Changed check after approval | T17, T49 |
| 6 | Custom case without expectations | T13, T48, T50 |
| 7 | Progress arrives during inspection | T41 |
| 8 | Required check loss disables bonuses | T04, T32, T64 |
| 9 | Pilot counts and retries | T26, T55 |
| 10 | Zero, eight and one missing grade | T05, T41 |
| 11 | One of five trials scored | T05, T34 |
| 12 | Unresolved budget under concurrency | T20, T25 |
| 13 | Interrupted after answer capture | T28, T29, T41 |
| 14 | Rerun versus edited skill | T35, T39 |
| 15 | Parent versus chosen baseline | T34, T42 |
| 16 | Imported order and verifier changes | T34, T52, T53, T58, T59 |
| 17 | Lower error rate | T51 |
| 18 | Subset export with errors | T51, T53, T54, T58 |
| 19 | Leaked reference and replacement | T16, T27, T35, T42 |

## Release boundaries

- **Offline demonstration** uses clearly labeled recorded answers. It proves navigation, storage, policy and calculations. It provides no evidence that an agent used a skill or that the skill improved a result.
- **Live evaluation** depends on verified per-stage capabilities. Show the specific missing permission, unsupported operation or unproven limit. Leave affected tasks unchecked if their checks cannot run. Never enable another provider, broader access or a host fallback to get past a blocker.
- **Deferred** work includes managed execution of third-party benchmarks, a new proxy service, automatic discovery across personal directories, arbitrary plugins, hosted history, a marketplace and migration of the archived Go prototype. Importing a report provides no authority to execute its contents.

## Follow-up requested during implementation

- [x] **T67 · Generate ranked drafts from the reviewed skill** · [Verification](verification.md#t67-ranked-skill-drafts) · [Quote and ranking regression tests](verification.md#t67-quote-and-ranking-regression-tests)
  - **Needs** T43, T50 · **Req** 2.2–2.4, 3.1–3.8, 4.1, 5.4
  - Read the reviewed file in independent, tool-free reviewer sessions. Consolidate overlapping proposals, rank the most important decisions first and use separate instructions for writing concrete tests. Save the results and provenance for inspection. Preserve explicit pack selection and frozen comparisons.
  - **Verify** Exercise distinct skills, overlap, ranking, cancellation, repeat viewing, unavailable models and isolation from scoring. Test the local adapter separately from deterministic checks. No cloud provider, credentials or execution of generated text.

- [x] **T68 · Review each proposed test independently** · [Verification](verification.md#t68-independent-draft-review)
  - **Needs** T67 · **Req** 3.2 to 3.7, 4.2, 5.1
  - Save the draft before a fresh reviewer examines its quoted rule, setup, task and private rubric for missing facts, contradictions or weak coverage. Show actionable concerns without grading or executing anything. Preserve earlier history.
  - **Verify** Check request bounds, interruption, missing and malformed reviews, independent inputs, CLI and terminal disclosures and a synthetic on-device smoke test.

- [x] **T69 · Choose the authoring model** · [Verification](verification.md#t69-authoring-models) · [Provider checks](verification.md#t69-provider-checks) · [Recovery and follow-ups](verification.md#t69-recovery-and-follow-ups) · [Terminal checks](verification.md#t69-terminal-checks)
  - **Needs** T68 · **Req** 4.1, 4.2, 4.7, 4.8, 5.1, 5.8
  - Select Astra or Neon at onboarding, change a default in Settings and override it for one draft. Keep sign-in with the provider, require approval for external work and preserve recorded packs and existing scores.
  - **Verify** Check saved preferences, provider availability, exact model routing, overrides, consent, cancellation and failures with synthetic inputs. Keep live calls subject to separate permission.
