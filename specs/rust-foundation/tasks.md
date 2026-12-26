# mdBench · Rust implementation tasks

**Awaiting task approval.** The [requirements](requirements.md) at `118cfa7` and [design](design.md) at `4a12b98` are approved. No implementation has started.

The first thing to try is the decision behind the app. Run 43 averages 8.4, up from 8.0. Find the test that lost four points, explain why and try a revised skill on the same ten tests. Prove that flow with a local walkthrough before investing in a live runner.

## How to use this list

- Work in numbered order, one unchecked task per pass. **Needs** names the direct prerequisites. Use one Rust package, small modules and only the interfaces needed for the current behavior. Paths are likely locations, not a requirement to create one file per task.
- Each section is a proposed independently revertible PR. Keep commits scoped. Before merging, run the section’s checks together and retain the previous working path. A code rollback must leave saved history readable or recoverable from a verified backup.
- Each **Verify** line is an acceptance test to add and run or a specific manual check. For Rust tasks keep a focused regression test with the change and run `cargo test --locked --no-default-features`. For terminal changes also run `cargo test --locked --features tui`. Record exact commands, outcomes and any limitations under the task and in [state.yaml](state.yaml) before checking it off. A skipped check stays open.
- Use a temporary local data directory, synthetic files, recorded answers, a fake clock and fake charges. Never infer live readiness from a fixture. Obtain explicit permission before adding dependency risk, authentication or network access. Document the exact dependency or permission needed, why existing options fall short and how to remove it. This plan grants no such access.
- Complete the offline path regardless of provider availability. The final section separates local readiness from live qualification. No paid activity, provider login or image downloads in ordinary tests.

## A. Walk the UI and verify one score

Design §§1–3, 7. Get the result reader right before building execution.

- [ ] **T01 · Try the complete flow**
  - **Needs** None · **Req** 1.1, 1.8, 6.1, 7.2, 9.1, 9.2
  - **Files** `docs/flow.excalidraw`, `docs/walkthrough.html`
  - Make an editable screen map and local, keyboard-driven Chrome walkthrough from the approved ASCII. Use realistic fixtures, visible focus and the same list across review, progress and scores. Include an interrupted run, failed grade, paste and version replacement.
  - **Verify** Open locally without a server. From a blank start reach ten tests, inspect #43 row 02, view #41, start a new version and return to the same row. Check 40×16 and 80×24 in monochrome.

- [ ] **T02 · Start one Rust application**
  - **Needs** None · **Req** 4.1, 4.6
  - **Files** `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/lib.rs`
  - Create a dependency-free CLI entry point and callable core. Reserve a disabled-by-default `tui` feature. Provide local help and reject unsupported commands without touching history.
  - **Verify** Build with no default features. Pipe `mdbench --help` without a TTY and check success, then verify an unknown command fails without prompting.

- [ ] **T03 · Calculate the initial score**
  - **Needs** T02 · **Req** 6.2, 6.3, 6.4
  - **Files** `src/score.rs`
  - Model four required findings and two disclosed improvements. Award two points per met requirement. Unlock extras only at eight. Keep wrong, inapplicable and missing evidence distinct.
  - **Verify** Exhaust all 64 combinations. Four met earns 8 before extras, three met with both extras earns 6. A missing required finding is unscored.

- [ ] **T04 · Read a complete and a partial scorecard**
  - **Needs** T03 · **Req** 6.1, 6.4, 7.8, 9.1
  - **Files** `src/results.rs`, `tests/fixtures/scorecard`
  - Project ordered rows with answers, reasons, evidence, test and trial coverage. Average valid trials per test, then scored tests equally. Round only for display, including negative ties.
  - **Verify** Reproduce 84/10 and 80/10. Check unequal trial counts, 0 and 8 plus one error giving 4.0, no scores showing a dash and one 10 with four timeouts showing 1/5.

## B. Select ten real tasks and freeze the work

Design §§2, 4–5. Only local files and reviewed pack data enter the plan.

- [ ] **T05 · Identify exact reviewed content**
  - **Needs** T02 · **Req** 1.7, 2.4, 7.1
  - **Files** `src/identity.rs`
  - Define versioned canonical records, immutable content digests and opaque activity IDs. Use an approved SHA-256 implementation. Separate suite identity from skill identity and run identity.
  - **Verify** Reorder map keys, move a skill, replace bytes under the same name and reorder suite members. Only material changes affect each digest. Two identical launches have distinct run IDs.

- [ ] **T06 · Capture safe skill inputs**
  - **Needs** T05 · **Req** 1.2, 1.3, 1.7, 5.2, 7.6
  - **Files** `src/input.rs`
  - Capture a Markdown file, a directory’s SKILL.md or multiline stdin plus explicitly reviewed files. Check permitted roots and stable file handles. Reject secrets and unsafe paths before retention. Keep no skill explicit.
  - **Verify** Swap a symlink mid-read, supply a pipe, conflicting paths, an empty file and a synthetic credential. Retain no unsafe bytes and preserve the prior draft. Edit the original after review and confirm the captured copy stays unchanged.

- [ ] **T07 · Load a data-only pack**
  - **Needs** T05 · **Req** 2.2, 2.4, 2.5, 4.5, 4.7
  - **Files** `src/pack.rs`, `tests/fixtures/packs`
  - Read bounded local manifests with upstream IDs, terms, capabilities and named checks. Fingerprint every referenced asset, runtime pin, verifier and metric. Reject executable declarations, missing assets and unsupported versions before activation.
  - **Verify** Load two sources with colliding short IDs. Change a shared template under the same tag. Only dependent cases get new digests. Refuse an escaping path without executing anything.

- [ ] **T08 · Ship a built-in CLI maintenance pack**
  - **Needs** T07 · **Req** 2.2, 2.3, 3.7, 6.3
  - **Files** `packs/cli-maintenance/`, `tests/fixtures/maintenance`
  - Write ten distinct assignments from the walkthrough with concrete starter material, required deliverables, public checks, withheld variations and two attainable improvements each. Include known answer records for offline testing separately from public inputs. These records demonstrate the presentation and scorer. A recorded runner must label them as simulations, never measurements of skill quality.
  - **Verify** Review all ten goals for duplicates. Check the conflicting rows case rejects equal winners, accepts identical repeats and accepts a later unique winner. A recorded answer must never appear in an assignment.

- [ ] **T09 · Select and edit a draft**
  - **Needs** T06, T08 · **Req** 1.4, 1.5, 1.6, 1.8, 2.1, 2.3, 2.4, 3.8
  - **Files** `src/draft.rs`
  - Resolve Auto by compatibility and behavior coverage or offer generation. Respect explicit source, seed, splits and limits. Default to ten distinct cases, one trial and skill alone. Add, remove, replace or edit by stable ID. Preserve unchecked custom items.
  - **Verify** Use a 13-case fixture for 10 → 8 → 13 with retained edits. Check zero, invalid input, a fixed eight-case pack and an indivisible split. No substitution, duplicate, unapproved removal or change in worker count.

- [ ] **T10 · Freeze a compatible suite**
  - **Needs** T09 · **Req** 1.6, 1.8, 2.2, 2.4, 3.6, 4.2, 4.7
  - **Files** `src/plan.rs`, `src/draft.rs`
  - Pin the reviewed case revisions, public and private inputs, selection provenance, checks and metrics. Resolve independently selected stage settings against runner, environment and evidence capabilities. Reject missing validation. Permit reviewed offline fixtures only under a distinct, recorded policy. Edits create variants.
  - **Verify** Freeze once for two conditions with 20 trial slots. Replace the skill without changing the suite. A missing patch capability, unresolved custom check or stale edit blocks planning before any call.

## C. Run one offline evaluation from the CLI

Design §§3–7. Complete a saved evaluation with one worker and a clearly labeled recorded runner.

- [ ] **T11 · Create a private local store**
  - **Needs** T05 · **Req** 4.5, 7.1, 7.5, 7.6
  - **Files** `src/store.rs`, `migrations/`
  - Open an owner-only local SQLite store with bounded artifacts, WAL and schema versioning. Persist related records and their history projection atomically. Keep temporary and journal files private.
  - **Verify** Inject a failed write, reopen and check that no partial record became visible. Verify directory and sidecar permissions. Read while another process commits.

- [ ] **T12 · Keep pinned packs and lifecycle notices**
  - **Needs** T07, T11 · **Req** 2.2, 2.5, 2.6, 8.1
  - **Files** `src/pack.rs`, `src/store.rs`
  - Activate verified releases atomically. Preserve permitted pins and record unavailable assets. Track forks, replacements and change lists. Filter Auto, warn on retired replays and block quarantined dependencies through affected ancestry.
  - **Verify** Install, update and remove one of two packs. Preserve prior scores and explain missing assets. Quarantine a leaking case and its edited fork. Allow a reviewed fixed successor with a fresh baseline.

- [ ] **T13 · Bind human review to a plan**
  - **Needs** T10, T11, T12 · **Req** 4.2, 4.3, 4.8, 5.1
  - **Files** `src/plan.rs`, `src/policy.rs`
  - Persist a canonical review document and use its digest as plan ID. Include current draft revision, stage recipients, permissions, retries, cost ceiling and approved evidence fields. Recheck pins, grants, expiry and lifecycle at launch.
  - **Verify** Change one check, model setting or recipient after review. Reject the old approval with a remedy and zero dispatches. Confirm a changed source path cannot replace captured bytes.

- [ ] **T14 · Expose local review to scripts**
  - **Needs** T13 · **Req** 1.2, 1.4, 4.1, 4.6, 4.8, 9.4
  - **Files** `src/cli.rs`, `src/report.rs`
  - Implement `plan` and `review` with literal paths, stdin, test count and stage settings. Define a versioned JSON envelope, stderr diagnostics and exit statuses shared by later commands. Render hostile terminal content inert.
  - **Verify** Run without a TTY. Parse stdout as exactly one JSON value. Check invalid input exits 2 and no terminal controls, credential values or prompts leak.

- [ ] **T15 · Authorize and reserve one stage**
  - **Needs** T13 · **Req** 5.1, 5.3, 5.8, 5.9
  - **Files** `src/policy.rs`, `src/store.rs`
  - Atomically check applicable grants, claim a logical job and reserve worker resources and the worst allowed charge. Use exact units across stages and retries. Persist ownership and the caller’s request key before handoff.
  - **Verify** Race two processes for a two-unit budget with one unit unresolved. Admit at most one more unit. Reject unknown tariffs, expired grants, oversized jobs and duplicate active claims.

- [ ] **T16 · Execute one recorded trial**
  - **Needs** T04, T15 · **Req** 4.3, 4.7, 5.2, 5.6, 5.7, 6.2
  - **Files** `src/runtime.rs`, `src/verify.rs`, `tests/fixtures/recorded`
  - Use an explicitly offline runner to return a bounded recorded deliverable in a fresh context. Check only declared typed values and fixture assertions locally. Separate private checks from inputs. Reject secrets before saving. Persist answer, evidence and outcome in stage order. Never execute fixture code.
  - **Verify** Run two cases with unique markers. Prove no cross-trial or private input exposure. A wrong answer can score zero. A missing artifact is unscored. Count zero judge and provider calls.

- [ ] **T17 · Manage headless grants**
  - **Needs** T14, T15 · **Req** 4.6, 4.8, 5.1, 5.8
  - **Files** `src/cli.rs`, `src/policy.rs`
  - Support trusted operator grant application and revocation from a protected file outside the checkout. Scope principal, input roots, stages, recipients, allowance and expiry. Keep the ledger outside untrusted write access. Support local interactive scope review using the same grant records.
  - **Verify** Use synthetic operator and job contexts. Block a writable policy, a pack-supplied grant, scope escalation and reuse across independent hosts. Revoke a valid grant between review and handoff.

- [ ] **T18 · Complete the first saved run**
  - **Needs** T14, T16, T17 · **Req** 4.1, 4.6, 4.8, 5.10, 7.1, 7.5
  - **Files** `src/cli.rs`, `src/run.rs`, `tests/offline.rs`
  - Connect `run`, `show` and request lookup to the core. Commit IDs, schedule and trial slots before launch. Execute the approved recorded suite sequentially. Save status and return the same IDs and exit status for the same request.
  - **Verify** Review and approve ten tests. Read #02 by trial after restart with the pack removed. Duplicate the request and count no new work. A key with changed payload fails. Map controlled outcomes to exits 0, 2, 3, 4 and 130. Test actual signal handling in section D.

## D. Keep workers busy and recover interrupted runs

Design §§4, 6. Make fan-out, cancellation and uncertain charges safe before adding more work.

- [ ] **T19 · Schedule ready work fairly**
  - **Needs** T18 · **Req** 5.3, 5.4, 5.9, 7.3
  - **Files** `src/scheduler.rs`
  - Fill and refill all permitted slots. Separate execution and assessment caps, share provider limits, rotate across cases and conditions and keep row order independent of completion. Enforce resource reservations and backoff.
  - **Verify** With eight ready jobs and two available slots keep both busy until the queue drains. Change capacity midway, exhaust an aggregate resource and check no oversubscription or busy loop.

- [ ] **T20 · Settle attempts and bounded retries**
  - **Needs** T19 · **Req** 5.5, 5.6, 5.8, 6.4
  - **Files** `src/scheduler.rs`, `src/store.rs`
  - Classify failures by stage. Retry eligible transient failures only within frozen limits. Preserve attempts, accept one outcome and settle each receipt once. Keep ambiguous delivery reserved.
  - **Verify** Inject a dropped acknowledgment, duplicate event, malformed output, low score and transient judge failure. Retry only safe work. A repeated judge attempt uses the same saved answer.

- [ ] **T21 · Stop at the handoff boundary**
  - **Needs** T20 · **Req** 2.6, 5.1, 5.4, 5.5, 5.9
  - **Files** `src/runtime.rs`, `src/scheduler.rs`, `src/cli.rs`
  - Serialize cancellation with the final lease, grant and quarantine checks. Stop owned workers on timeout or revocation. Prioritize stop over progress. Ignore late grades but settle late charges.
  - **Verify** Stop before and after handoff, quarantine an active case and force a timeout. Verify no unauthorized send, retained results and correct unresolved amounts. Ctrl+C checkpoints and returns 130.

- [ ] **T22 · Recover jobs after process loss**
  - **Needs** T21 · **Req** 5.5, 5.8, 5.10, 7.5
  - **Files** `src/recovery.rs`, `src/store.rs`
  - Persist job owners, unique runtime labels and request handles. Require abandoned owner locks before cleanup. Reconcile proven receipts or keep uncertain work blocked. Resume only missing safe stages with renewed authority.
  - **Verify** Kill a coordinator after storing an answer. Two simultaneous continuations produce one grading claim. A stale heartbeat cannot steal a live worker. No other simulated runtime handle is touched. No implicit retry on reopen.

- [ ] **T23 · Expose continuation and reconciliation**
  - **Needs** T17, T22 · **Req** 4.6, 4.8, 5.10, 7.1
  - **Files** `src/cli.rs`, `src/recovery.rs`
  - Add `plan --continue` and `--reconcile` for authorized remaining stages and status-only queries. Show unresolved amounts and safe remedies. A changed plan or repetition of finalized work gets a linked run.
  - **Verify** Repeat a cancelled request and recover its exit status. Continue with a fresh request key. A status query cannot resubmit work. Closing a partial run preserves every accepted grade.

- [ ] **T24 · Protect history across failures and upgrades**
  - **Needs** T22 · **Req** 5.8, 7.5, 7.6
  - **Files** `src/store.rs`, `migrations/`, `tests/recovery.rs`
  - Bound checkpoints and WAL growth. Back up before migrations. Isolate damaged records and use read-only recovery on incompatible schemas or integrity failures. Restored histories confer no grants or pending dispatch rights.
  - **Verify** Inject disk full, corrupt one record and fail a migration. Reopen valid neighbors. Restore a pre-charge backup and prove it cannot recreate spend or restart a queue.

## E. Explain scores and compare like with like

Design §§1, 4, 7. Inspect evidence, replay a saved version and separate comparisons from ancestry.

- [ ] **T25 · Control who can see each artifact**
  - **Needs** T16 · **Req** 3.1, 5.1, 6.1, 6.6, 7.6, 7.9
  - **Files** `src/evidence.rs`, `src/report.rs`
  - Extend the safe local capture format. Tag evidence by job, trial, kind, digest, length, completeness and audience. Build allowlisted projections for judges, local readers and public reports. Restrict derived reasons and mark omissions.
  - **Verify** Follow synthetic secrets, hidden inputs and an oversized patch through capture, display and export. A display excerpt keeps complete evidence usable. A truncated or changed required artifact blocks grading.

- [ ] **T26 · Validate mixed judgments**
  - **Needs** T20, T25 · **Req** 3.7, 4.3, 5.7, 6.2, 6.3
  - **Files** `src/judge.rs`, `src/score.rs`
  - Scope a fresh recorded judge to frozen criteria and permitted evidence. Validate the versioned rating schema. Implement deterministic, judged and combined rules. Record conflicts and explain gated improvements.
  - **Verify** Reject duplicates, missing or foreign citations, unsupported ratings and extra fields. A correct figure with a false recommendation loses credit. A deterministic failure vetoes a favorable judgment. A pure fixture needs no judge.

- [ ] **T27 · Keep regrades separate**
  - **Needs** T23, T26 · **Req** 4.2, 6.6, 7.4, 7.10
  - **Files** `src/grade_set.rs`, `src/cli.rs`
  - Bind grade sets to full policy identity and immutable evidence. Add regrade planning and grade-set selection. Distinguish judge-only prerequisites from re-verification inputs. Preserve the default original.
  - **Verify** Change only the judge. A 9/10 set cannot borrow a tenth grade. An identical request reuses its grade. A missing starter blocks verifier replay with an actionable reason.

- [ ] **T28 · Decide when two scores can be compared**
  - **Needs** T04, T27 · **Req** 6.5, 7.3, 7.4, 7.7, 7.8, 7.10
  - **Files** `src/compare.rs`, `src/cli.rs`
  - Match by case IDs and complete control manifests. Require uniform grading, defined direction for improvement labels and sufficient coverage. Show signed per-case and aggregate changes, limitations and ranges. Allow in-place baseline selection with `compare`.
  - **Verify** Reorder rows, change effort or verifier, pair unknown settings and omit a trial. Suppress invalid deltas. Show historical +0.4 overall and −4.0 on row 02. Compare #43 against #42 without changing parent #41.

- [ ] **T29 · Replay a skill or replace it**
  - **Needs** T18, T28 · **Req** 1.7, 1.8, 7.1, 7.2, 7.3
  - **Files** `src/run.rs`, `src/cli.rs`
  - Add plans for rerun, new version and without skill. Reuse the suite and settings. Load saved bytes on rerun and newly reviewed bytes for replacements. Save parent and skill availability separately from verified use.
  - **Verify** Move an unchanged file, then edit it. Confirm version reuse, divergent reviewed bytes and new run IDs. Require acknowledgment when the declared name changes. Missing evidence of use remains unknown.

- [ ] **T30 · Launch planned comparisons**
  - **Needs** T19, T26, T29 · **Req** 1.8, 5.2, 7.3, 7.7, 7.8
  - **Files** `src/compare.rs`, `src/scheduler.rs`
  - Implement `--compare-without-skill` and multiple reviewed conditions on one frozen suite. Record randomized balanced order, actual schedule and one run per condition. Withhold labels and prior outputs from judges.
  - **Verify** Check ten cases yield 20 single trials. With fixed seeds, reverse completion order and vary occupancy. Confirm stable membership, isolated conditions and no delta while either side is incomplete.

## F. Drive the same workflow in OpenTUI

Design §§1–3. Connect the approved screens to the same operations used by scripts.

- [ ] **T31 · Render the approved reader**
  - **Needs** T01, T04, T25 · **Req** 4.1, 6.1, 9.1, 9.2, 9.4
  - **Files** `Cargo.toml`, `src/ui.rs`, `src/ui/reader.rs`
  - Add the approved optional OpenTUI binding behind `tui`. Render the scorecard, selected test, Expected and Result from a read-only snapshot. Separate trusted controls from bounded plain text. Guard terminal restoration.
  - **Verify** Run the walkthrough fixture in a real terminal and monochrome snapshots at 80×24, 40×16 and 39×15. Check wide glyphs, combining marks, terminal escapes, scroll, resize, panic restoration and headless build without native libraries.

- [ ] **T32 · Choose a skill without launching**
  - **Needs** T06, T29, T31 · **Req** 1.1, 1.2, 1.3, 1.7, 7.2, 9.2, 9.3
  - **Files** `src/ui/setup.rs`
  - Show first-use setup or newest-first history. Accept supplied paths, editable prefill, Tab completion, file replacement, inspect and multiline paste. Implement keyboard Vim toggle and safe edit cancellation. Share the field with New version.
  - **Verify** Navigate from an empty field, paste run shortcuts and toggle Vim with F2. Preserve text and cursor. Without Ctrl+Enter use Tab and Enter to accept. Selecting a file never starts work.

- [ ] **T33 · Edit the numbered list and approve work**
  - **Needs** T09, T13, T30, T32 · **Req** 1.4, 1.5, 1.6, 1.8, 2.1, 2.3, 3.6, 4.8, 5.1, 9.1
  - **Files** `src/ui/draft.rs`, `src/ui/plan.rs`
  - Keep count, comparison choice, source and edits in place. Show setup, criteria and checks in the reader. Preview effective limits, conditions, changed permissions and recipients. Keep Result unavailable until scored.
  - **Verify** Edit a case while changing counts. Decline a scope change and count no launch. Launch an approved recorded run with one deliberate action. Retain the selected row and scroll.

- [ ] **T34 · Keep the list responsive under load**
  - **Needs** T21, T23, T33 · **Req** 5.4, 5.5, 5.10, 6.1, 9.1, 9.2
  - **Files** `src/ui/events.rs`, `src/ui/reader.rs`
  - Move store reads and dispatch off the UI thread. Coalesce progress in a bounded channel and refresh snapshots on gaps. Preserve focus and expose output, attempts, Stop, Continue and Resolve.
  - **Verify** Flood progress while reading Expected during a write lock. Stop must still work. On a failed judge open saved output from Test with Result disabled. Resume at the correct row.

- [ ] **T35 · Finish the comparison loop**
  - **Needs** T27, T28, T29, T30, T34 · **Req** 1.8, 6.6, 7.2, 7.5, 7.10, 9.1
  - **Files** `src/ui/history.rs`, `src/ui/reader.rs`
  - Wire comparison and grade pickers, condition and trial navigation, prior answers, rerun, new version and Main. Show incompatible baselines with reasons. Distinguish local reading from fresh work.
  - **Verify** Rehearse #41 → #43 → baseline #42 with keyboard alone. Change grade sets, switch conditions during progress and return from evidence. Assert no call on history selection.

## G. Generate difficult tests and check their quality

Design §§4–7. Extend the existing draft and scheduler. No second execution pipeline.

- [ ] **T36 · Version the authoring instructions**
  - **Needs** T09, T13, T25 · **Req** 2.3, 3.1, 3.2, 3.3, 3.4
  - **Files** `policies/authoring.md`, `src/author.rs`
  - Capture generator, settings and policy revisions for creation, extension and repair. Require a real deliverable, three relevant sources, three interacting rules, a resolvable conflict, boundary and preserved behavior. Flag shortcuts and renamed duplicates.
  - **Verify** Review a code starter and a conflicting writing brief. Reject example copying, three decorative sources and renamed variants. Keep withheld materials outside the assignment.

- [ ] **T37 · Generate recoverable draft slots**
  - **Needs** T22, T36 · **Req** 1.6, 3.1, 3.6, 5.4, 5.8, 5.10
  - **Files** `src/author.rs`, `src/recovery.rs`
  - Run authorized recorded authoring through the shared job ledger. Reserve stable slots before batches, save items independently, track validation and reject late writes to revised items.
  - **Verify** Interrupt after six of ten saved with four validated. Reopen six, request only the missing four and retain two waiting for checks. An unresolved batch remains reserved. No evaluation starts.

- [ ] **T38 · Validate generated code cases**
  - **Needs** T16, T26, T37 · **Req** 3.3, 3.5, 3.7, 5.7
  - **Files** `src/validate.rs`, `tests/fixtures/code`
  - Require at least nine mapped behavioral examples, unchanged starter failure, controls, regressions, both sides of a boundary and an unseen variation. Validate two sound solutions and two different mistakes using recorded observations in offline tests.
  - **Verify** Fail a starter that already meets the target, a missing boundary and two controls failing for the same reason. Require an isolated verifier before accepting a real execution-dependent case.

- [ ] **T39 · Validate writing and user-defined checks**
  - **Needs** T26, T37 · **Req** 3.4, 3.5, 3.7, 3.8, 4.3
  - **Files** `src/validate.rs`, `tests/fixtures/writing`
  - Validate writing controls with an independent judge and frozen anchors. Check audience, channel, authority, quantities and omissions. Let custom authors supply or request declarative checks. Record the selected validation policy and observed control outcomes.
  - **Verify** Accept equivalent valid derivations. Reject two plausible errors for distinct reasons. Block an unapproved check, an invented rubric field and a supplied script. A checkless item stays editable.

- [ ] **T40 · Connect draft authoring to scripts**
  - **Needs** T35, T38, T39 · **Req** 1.6, 3.1, 3.6, 3.8, 4.2, 4.6, 4.8, 5.4
  - **Files** `src/cli.rs`, `tests/author_cli.rs`
  - Expose creation, draft show and revision-checked edits, proposed checks, validation, continuation and reconciliation. Review each stage with its own bounds. Freeze the approved revision with `plan --draft`.
  - **Verify** Follow design §4’s P1–P3 script. Change a single case to invalidate only dependent checks and stale approval. Confirm generation never autoruns evaluation or calibration.

- [ ] **T41 · Review generated tests in the terminal**
  - **Needs** T35, T40 · **Req** 1.6, 3.6, 3.8, 5.4, 9.1
  - **Files** `src/ui/draft.rs`
  - Expose creation, proposed checks, validation and recovery through the existing list. Return to the edited case after each stage.
  - **Verify** Repeat the headless example with the keyboard. Cancel mid-generation, reopen Main, inspect unverified items and recover without a new evaluation. Preserve a checkless draft after declining a proposal.

## H. Preserve outside results and measure difficulty

Design §§5, 7–8. Keep native metrics and calibration separate from ordinary evaluation.

- [ ] **T42 · Preserve native rewards and export safe results**
  - **Needs** T25, T28 · **Req** 6.5, 7.6, 7.9
  - **Files** `src/metrics.rs`, `src/report.rs`, `src/cli.rs`
  - Support native units, direction, denominator, aggregation and missing-data rules. Export versioned JSON with comparison metadata and readable Markdown. Reimport allowed mdBench fields without fetching data.
  - **Verify** Round-trip a subset with multiple rewards and omitted evidence. Show 12% to 9% as −3 percentage points. Mark improvement only when direction warrants it. No synthetic ten-point score or leaked private material.

- [ ] **T43 · Read saved BenchFlow reports**
  - **Needs** T42 · **Req** 4.4, 4.5, 6.5, 7.4, 7.9, 8.1
  - **Files** `src/import.rs`, `tests/fixtures/reports`
  - Add a versioned offline reader using permitted representative fixtures. Exercise the pinned SkillsBench offer-letter task from design §5. Distinguish reported and derived values, retries, upstream IDs, omissions and unavailable operations.
  - **Verify** Import 12 of 86 with repeated trials, timeout and verifier error. Reorder records, insert a duplicate key and alter a total. Reject unsupported formats without side effects. Missing provenance blocks comparison. Unavailable fixtures keep compatibility unverified.

- [ ] **T44 · Read saved Harbor reports**
  - **Needs** T43 · **Req** 4.4, 4.5, 6.5, 7.9
  - **Files** `src/import/harbor.rs`, `tests/fixtures/reports`
  - Map the independently verified Harbor format and version to the same native records. Separate retries from repeated trials and unsupported fields from genuine missing outcomes.
  - **Verify** Use a permitted fixture with two trials and a retry. Verify counts after reordering. Missing stable IDs leave inspection available without comparison. No fixture means no compatibility claim.

- [ ] **T45 · Read outside results in place**
  - **Needs** T35, T43, T44 · **Req** 4.4, 7.5, 7.9, 7.10
  - **Files** `src/cli.rs`, `src/ui/history.rs`
  - Expose `import` and open imported records through existing history and baseline selection. Explain replay restrictions, unknown provenance, subsets and missing evidence before offering operations.
  - **Verify** Open an exported report without the original pack. Verify native metrics and errors in CLI and TUI, unavailable replay, no network calls and untouched earlier history after a bad import.

- [ ] **T46 · Run a separately approved pilot**
  - **Needs** T30, T42 · **Req** 5.8, 7.7, 8.2, 8.3
  - **Files** `src/calibration.rs`, `src/plan.rs`
  - Freeze policy, target, direction, controls and case identity. Plan five independent trials per condition and case with randomized order, blind judgments, explicit cost and no answer reuse. Record sampling guarantees.
  - **Verify** Plan ten cases for 100 trials before retries. Verify a declined pilot spends nothing, deterministic repetition is labeled and an unknown target blocks launch.

- [ ] **T47 · Interpret and retain pilot findings**
  - **Needs** T12, T45, T46 · **Req** 8.1, 8.2, 8.3, 8.4
  - **Files** `src/calibration.rs`, `src/cli.rs`, `src/ui/history.rs`
  - Expose pilot plans, findings and uncertainty. Keep challenge and regression revisions separate. Require explicit review for lifecycle changes. Display only calibration matched to current controls.
  - **Verify** Check unaided 3/5 versus 4/5, Wilson interval near 38%–96%, neither condition hitting target, missing outcomes and unverified independence. Change model or case and retain prior findings while showing current difficulty as unmeasured.

## I. Prove the offline release and qualify live operation separately

Design §§6, 8–9. No live profile is selectable until its own evidence is complete.

- [ ] **T48 · Rehearse the offline product**
  - **Needs** T24, T40, T41, T45, T47 · **Req** 4.1, 4.5, 4.6, 7.5, 9.1, 9.2
  - **Files** `tests/journey.rs`, `docs/verification.md`
  - Run the approved acceptance examples end to end. Compare CLI and TUI records for the same scripted actions. Substitute a second compatible source, grader, runner and test store at their boundaries. Document supported limits.
  - **Verify** Run both feature suites and the keyboard walkthrough in a clean directory. Trace all 19 acceptance examples to observed results. Record unsupported formats and missing platform evidence explicitly.

- [ ] **T49 · Check an isolated runtime offline**
  - **Needs** T21, T22, T25 · **Req** 4.7, 5.2, 5.5, 5.7, 5.9
  - **Files** `src/runtime/oci.rs`, `tests/isolation.rs`
  - Use a preapproved local Linux OCI engine and pinned image. Probe read-only mounts, ownership, denied access, network isolation, hard resource limits and cleanup. Keep the capability disabled without proof.
  - **Verify** Use an inert local probe to test each boundary and forced termination on Linux and the macOS VM. Missing prerequisites yield a blocker. No pull, fallback or host execution.

- [ ] **T50 · Verify bounded patches away from answers**
  - **Needs** T38, T49 · **Req** 3.3, 3.7, 4.7, 5.7, 6.6
  - **Files** `src/patch.rs`, `src/verify.rs`
  - Accept strict bounded unified diffs on allowed existing files. Check context and resulting manifest. Supply one input at a time to isolated code, keeping expected values outside. Reuse the verifier for controls and regrades.
  - **Verify** Reject links, binary changes, renames, offsets, overlapping hunks and escaping paths. Prove the starter fails and two alternate correct patches work. Distinguish invalid deliverables from broken infrastructure.

- [ ] **T51 · Exercise the candidate provider offline**
  - **Needs** T23, T30, T49 · **Req** 4.2, 4.7, 5.1, 5.2, 5.8, 7.3
  - **Files** `src/runtime/codex.rs`, `docs/verification.md`
  - Build an offline adapter test with a simulated tool-disabled Codex client and transport. Require a clean instruction manifest, one final deliverable and a per-attempt budget. Keep this profile unavailable for live work.
  - **Verify** Inject an ambient skill, changed model, tool request, redirect, extra billable call and mid-request revocation. Reject each. Confirm a client alias alone cannot establish model identity.

- [ ] **T52 · Qualify the live profile only with explicit permission**
  - **Needs** T48, T50, T51 · **Req** 4.2, 4.7, 5.1, 5.2, 5.8, 7.3
  - **Files** `src/runtime/codex.rs`, `docs/verification.md`
  - After separate approval for the runtime, credentials and provider access, test the packaged client and approved transport against instrumented endpoints. Prove enforcement of the offline contract. Keep credentials away from candidates.
  - **Verify** Require successful isolation and cost probes, then obtain explicit approval for one bounded real pair. Record the resolved model, delivery, use or unknown and reconciled charges. Leave live support blocked if any guarantee fails.

## Release boundaries

- **Offline demonstration** uses clearly labeled recorded answers. It proves navigation, storage, policy and calculations. It provides no evidence that an agent used a skill or that the skill improved a result.
- **Live evaluation** depends on verified per-stage capabilities. Show the specific missing permission, unsupported operation or unproven limit. Leave affected tasks unchecked if their checks cannot run. Never enable another provider, broader access or a host fallback to get past a blocker.
- **Deferred** work includes managed execution of third-party benchmarks, a new proxy service, automatic discovery across personal directories, arbitrary plugins, hosted history, a marketplace and migration of the archived Go prototype. Importing a report provides no authority to execute its contents.
