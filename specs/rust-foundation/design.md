# mdBench · Rust foundation design

**Design for review** · Based on the [approved requirements](requirements.md) at `118cfa7`. All screens, IDs, commands and results below illustrate the proposed product. No benchmark has been run.

For the product decision, read sections 1–2. Sections 3–7 describe the runtime and its contracts. Sections 8–9 map the approved criteria to checks and identify what still needs proof.

## 1. Start with the decision

**Would I keep this change to my skill?** The average rose by 0.4, yet run 43’s patch accepted conflicting rows that run 41’s patch rejected. Select the second row to inspect the four-point drop. A single historical comparison cannot establish the cause.

```text
  Ponytail v2   #43          [C vs #41]
  CLI maintenance              Historical

    01  Export flags          10.0   +2.0
  > 02  Conflicting rows       6.0   -4.0
    03  Retry budget           8.0   +2.0
    04  Partial writes         8.0    0.0
    05  Unicode labels         9.0   +1.0
    06  Stream resume          8.0    0.0
    07  Duplicate events      10.0   +2.0
    08  Empty input            8.0    0.0
    09  Atomic export          9.0   +1.0
    10  Interrupted import     8.0    0.0

  Average   10/10 tests        8.4   +0.4
  10/10 trials       One trial per test

  R Rerun    V New version    M Main
```

```text
  02  Conflicting rows          6.0 / 10
  Test       Expected       [Result]

  Two rows for A claim revision 3.
  The patch kept the last one.

    if rev >= saved.rev:
        saved = row

  +2  Picks the newest revision
  +2  Ignores identical repeats
   0  Accepts conflicting winners
  +2  Preserves customer order
   0  Bonuses require all four

  Esc Back       Left/Right Other test
```

The reader keeps the full answer, prior answer and supporting observations one key away. The four lost points were two for the missed check and two previously earned bonuses. An alternate correct implementation can earn full credit.

```text
  02  Conflicting rows           #43
  [Test]       Expected       Result

  Repair restore() in import.py.
  Return a patch. Keep the public API.

  1  import.py        starter
  2  restore.csv      reproduction
  3  contract.md      revision rules

  Two rows for A both claim revision 3.
  The importer keeps the last name.

  1-3 Open source    E Expected
```

```text
  02  Conflicting rows           #43
  Test       [Expected]       Result

  A,3,Ada      A,3,Eva
  Reject the batch. Neither row wins.

  Keep the newest revision per ID.
  Ignore identical repeats.
  Reject conflicting winners.
  Preserve first-seen customer order.

  Extra   Name both lines in the error.
          Add a regression test.

  T Test      R Result      Esc Back
```

The public contract names the two optional improvements. A withheld variation adds a newer revision after two older conflicting rows. The older conflict no longer decides the outcome. The operator can inspect permitted examples, but the executing agent gets only the assignment, approved public files and selected skill condition. During review the same reader has Result disabled.

**Default path** · Choose a skill → review ten tests → run → inspect a score. The numbered list stays in place from review to completion. A new version goes from an existing result to one editable source field and back to that same list.

## 2. One menu, one list, one reader

### Entry and setup

```text
  mdBench                         ? Help

    New evaluation

  > #43   Ponytail v2       8.4   Today
    #42   Without skill     7.3   Today
    #41   Ponytail v1       8.0   Mon
```

```text
  New evaluation

  Skill       Ponytail / SKILL.md
  Benchmark   Auto · CLI maintenance
  Tests       -  10  +
  Compare     Off

  > Review tests      B Paste    ? Help
```

- First use opens setup with the path row focused. Main keeps New evaluation above newest-first history. Returning users start on their latest run. Enter reopens it locally. A supplied path skips Main. Esc returns to Main without losing edits. The setup example shows focus after choosing a file.
- In navigation, `>` marks focus. Tab or arrows move, Enter activates only the focused control and Esc goes back. Select Skill or File to edit or B to paste. In an editor, printable keys always enter text or Vim commands. Esc leaves editing before navigation shortcuts become active. Tab and Shift+Tab move between fields outside text entry. Help lists only bindings for the current context.
- Resolve a directory to `SKILL.md`. Start at the last path or `~/.agents/skills/` with existing text selected. Expand a leading home prefix. Tab completes a path, arrows move among matches and Enter selects the highlighted match even from an empty field. The selection returns to navigation with the action focused. The same keystroke can never launch work. Never execute the field. Preserve invalid input for correction. No unrelated root scans.
- In the paste editor, Enter inserts a newline. Tab moves focus to **Use text** and Enter on that control accepts. Ctrl+Enter is an optional shortcut only when distinguishable. Tab also reaches a labeled Vim toggle. F2 toggles directly. Start off and retain text and cursor across modes. In normal mode support movement, insert, append and delete. Esc leaves insert mode first. Leaving Paste retains its pending draft without applying it. Never write to the source.
- Use I from navigation to inspect the exact captured contents and included files. An edited source stays on the reviewed copy until refreshed. Only explicitly included, root-confined regular files travel with the skill. Show unsupported attachments before use. Changing a declared skill name on New version requires acknowledgment.
- The count is editable with −, + or direct integer entry during setup and review. It counts distinct tasks. Changing it leaves repetitions and workers alone. Increase by adding only the difference. Before removing edited rows, identify them and let the user change the selection or cancel. A limit shows the available count and source alternatives in place. Never silently clamp or fill from another source.
- Auto shows the resolved pack, revision and selection or the proposed generation policy. The action reads **Review tests** for available work and **Create tests** for generation. A custom row accepts the assignment, setup and optional expected answer. Missing checks stay visible in the draft with an option to propose them. Keep the other edits intact on failure or cancellation.

### Comparing without another menu

**Compare** is optional. In setup choose skill alone, without skill alone, or a planned comparison of selected conditions. Without skill is an explicit condition and needs a selected suite or a task brief. A missing file never turns into that condition. The review shows the work before launch, for example **10 tests × 2 conditions × 1 trial = 20 trials**. Authoring happens once. Both conditions use that exact frozen selection.

On any saved result, C or Enter on **[C Compare]** opens a baseline picker over the list, including on imported reports. When paired, show **[C vs #41]**. Selecting a saved baseline is local. Show incompatibility reasons on disabled rows. Offer new runs only for replayable inputs, behind a distinct launch action. A fresh comparison reruns all selected conditions. Pairing existing results is historical.

When regrades exist, G on the result list opens **Grades**. Choose a complete or partial revision to inspect its coverage and scores. C also lets you select the baseline’s revision. Leave the original selected by default. Show the active revision whenever it differs from the original. Offer **Regrade** here only when supporting evidence is available, otherwise explain what is missing.

During a planned comparison, a pinned line gives both conditions and total progress. For example, **Skill 4/10 · None 3/10 · 7/20 trials**. Tab to that line and use Left/Right to switch conditions while retaining the selected case. Enter opens that condition’s trial reader. Show per-condition counts and average with no delta until both sides qualify. For more conditions, show the focused condition, position and total with the full breakdown in the picker.

```text
  New version          From #41 · v1

  File   ~/.agents/skills/pony/SKILL.md
         Ponytail v2

  Codex    $2.00 max     S Plan
  > Run      B Paste     I Inspect
```

Rerun reuses saved bytes. New version rereads the source or accepts a replacement and inherits the frozen suite and settings. Changing a file or accepting pasted text returns to the Run control. Only a new Enter on Run starts work. The parent is fixed at creation. A compatible parent is the default baseline, which can change independently. For example #43 can be compared with #42 without rewriting its parent #41. A report missing replay inputs shows the reason in place of an unusable action.

### Review, execution and exceptions

```text
  CLI maintenance             10 tests

    01  Export flags             Ready
  > 02  Conflicting rows        Checks
    03  Retry budget             Ready
                          7 more below

  Review checks on 02 before running.
  Codex   10 trials   $2.00 max  S Plan

  E Edit       A Add        ? Help
```

Once the last gap is resolved, the footer offers **R Run**, **A Add** and **? Help**. In a reader R selects Result. Dollar amounts illustrate a user-selected ceiling.

```text
  Ponytail v2                3/10 scored
  4 active                     2 waiting

    01  Export flags                10.0
  > 02  Conflicting rows         Scoring
    03  Retry budget             Running
    04  Partial writes              8.0
    05  Unicode labels            Queued
    06  Stream resume           Unscored
                            4 more below

  Average  3/10 tests                9.0
  3/10 trials                  Partial
  Enter Inspect    Esc Stop    ? Help
```

- In the draft, Enter opens a test, A adds a case, E edits or replaces the selection, and D removes it. Tab to the count for −, + or direct entry. The edit surface includes the assignment, setup and checks. **Propose checks** previews authoring scope. **Review checks** shows proposed criteria and any missing examples. Approve them to validate the case. Keep the draft open until validation succeeds. Run stays unavailable with a reason while checks are missing. Show secondary commands in ? Help.
- In the reader, T/E/R switch Test, Expected and Result. Use a source number to open its contents. Label the locked tab **Result (none)** until the first valid score. Left/Right moves between tests. `[` and `]` move between trials. A opens that trial’s attempts, ordered by stage and ordinal. Use arrows and Enter to inspect diagnostics. O opens saved output and P opens the selected baseline’s answer when available. Bindings are scoped to the current surface.
- Run accepts the reviewed, validated draft and freezes it. Keep a short plan line above the footer before launch. New version inherits the suite. Keep the count out of the file editor. S opens the full plan, including conditions, trial counts, stage limits and effective settings. A disclosure appears only for uncovered scope, spending or access. Show recipient, data categories, bound, changes and cancel there. Ordinary replay with valid grants needs no settings wizard. The plan and effective settings remain inspectable. Declining never starts affected work.
- Generation and validation use the same list. Reserve one numbered row per requested case. Show **Drafting**, **Checking**, **Needs review** or **Ready**. Keep saved drafts on Main with their progress. Let users inspect completed items or stop work. An arriving result updates its own row without moving focus, scrolling the list or changing the open tab.
- The reader stays usable during work. Pin the trial count, status and **O Output** when applicable. Saved answers remain available from Test via **View output** even when grading fails. Show the cause of any error, including exhausted limits. Keep scored and unscored attempts distinguishable. Esc closes one layer at a time, returning from output to the prior tab and then to the same row and scroll position. On the running list Esc offers Stop and keep work or Continue. Ctrl+C begins controlled cancellation.
- Interrupted drafts and runs open with **K Continue** in place of the launch action. K previews the remaining work from the first safe incomplete stage. If a charge or delivery is uncertain, show **Resolve** with the outstanding request and reserved amount. Resolution checks existing receipts or asks approval for a provider status query. It never resubmits the original work. Without proof, retain the reservation and block that stage. The user can close the run with partial results. A changed plan starts a linked run.

A trial can have an answer even when its judge fails. This example shows an unscored trial before any valid score has arrived.

```text
  02  Conflicting rows             ?
  [Test]   Expected    Result (none)

  Trial 3/5    Judge timeout
  Answer saved. No score yet.

  O View output        A Attempts
  [ ] Trials           Esc Back
```

**Terminal contract.** Use one centered column up to 80 cells, terminal typography, blank lines between groups, a single focus accent and an ASCII marker. Right-align numbers and reserve the sign column. At 40×16 pin a short heading, summary and footer, scroll rows around focus, abbreviate paths in the middle and expand long content only in the reader. For long warnings, approval details and pickers use a scrollable overlay with a pinned title and actions, defaulting to Cancel. Esc restores the previous view. Keep critical values fully readable before acceptance. Stack metadata before clipping meaningful numbers. Give warnings space before optional hints. Below minimum, preserve edits and selection behind a resize notice. Measure display cells, including wide characters and combining marks. No color, pointer, image or special font is essential. Draw trusted controls separately from bounded plain text. Never interpret embedded terminal controls, links, remote images or pasted key sequences as actions.

At 40×16, one possible scrolled view keeps the comparison visible while the selection moves. Use a single 40-cell row for the visible comparison heading and a dedicated coverage line.

```text
 Ponytail v2   #43   [C vs #41]    ?
 CLI maintenance  History  10/10 trials

   01  Export flags         10.0  +2.0
 > 02  Conflicting rows      6.0  -4.0
   03  Retry budget          8.0  +2.0
   04  Partial writes        8.0   0.0
   05  Unicode labels        9.0  +1.0
   06  Stream resume         8.0   0.0
   07  Duplicate events     10.0  +2.0
   08  Empty input          8.0   0.0
 1 trial/test · Observed   2 more below

 Average  10/10 tests        8.4  +0.4

 R Rerun    V New version    M Main
```

## 3. Affected areas and ownership

One Rust command, `mdbench`, with a shared evaluation core. Build the CLI independently of the renderer. Put [OpenTUI’s Rust binding](https://opentui.com/docs/bindings/rust/) behind a [Cargo feature](https://doc.rust-lang.org/cargo/reference/features.html) named `tui`. A headless build links no OpenTUI native libraries. Both builds use identical commands, policy checks and record formats. An interactive request on a headless build explains which package to install.

Only the UI thread owns widgets. Background workers perform database reads, planning, validation and dispatch. A bounded channel coalesces progress by row. A sequence gap or overflow triggers an asynchronous snapshot refresh. Persist outcomes before notification. Cancellation has a separate priority path. Guard raw mode and the alternate screen, restore them on exit and panic, and route catchable signals through shutdown. After a forced kill, rely on stored checkpoints for recovery.

```text
  Terminal events          CLI arguments
          \                   /
           Review and run operations
          /          |             \
    Case sources   Planner       History
                      |             ^
                   Scheduler -----> Store
                      |             |
            Isolated attempts       |
                      |             |
               Check and grade -----+
```

| Rust area | Owns | Boundary |
| --- | --- | --- |
| Presentation | Keys, focus, viewport, CLI parsing, JSON and Markdown output | Reads snapshots and progress. Sends typed intents. No scoring, shell or permission decisions. |
| Evaluation | Input review, draft edits, freezing, planning, approvals, comparison eligibility | Resolves effective settings once. Returns a decision or a precise blocker. |
| Sources | Local packs, generated drafts, authoring policies, offline report readers | Produce typed data and provenance. Cannot grant access or execute checks. |
| Runtime | Scheduling, limits, isolated environments and provider adapters | Receives an authorized stage and a narrowly scoped input. Emits keyed events and evidence. |
| Assessment | Validation, deterministic verification, model grading, aggregation and calibration | Checks the required evidence and returns a versioned result. Never mutates an earlier grade. |
| Persistence | Immutable records, authorization ledger, evidence and recovery | Single transaction boundary for work admission and accepted outcomes. Exposes a local history projection. |

These are ordinary modules in one application. Use concrete local implementations with narrow interfaces at the points below. No background service, arbitrary plugin loader, Go backend or application code in this phase. The previous Go tree is archival. No automatic migration or execution of legacy files.

## 4. Data flow and durable identity

1. **Inspect.** Capture bounded, reviewed bytes from a file, an explicit folder selection or paste. Reject traversal, symlinks leaving the allowed root, special files, unstable reads, conflicting normalized paths and secret-bearing inputs. Read through verified handles. Hash the captured bytes, never a later reread. Use a separate verified snapshot when the user chooses New version.
2. **Draft.** Select a compatible source or prepare an authoring request. Authorize any external stage first. Validate cases against the selected policy, retaining failures for repair. A preview or draft never starts trials.
3. **Freeze.** Human review accepts the exact validated selection. Snapshot both the public and private portions separately. Recheck pack status, capability requirements, material settings, spend and recipients before any dispatch. A change invalidates affected approval.
4. **Run.** Commit the comparison group, one run per condition, all planned trial slots and randomized schedule before admitting attempts. Send each attempt only its authorized projection. Checkpoint a bounded answer before starting assessment.
5. **Assess.** Verify deterministic findings, collect any independent ratings, validate their evidence references and calculate totals locally. Commit accepted evidence and stage state before publishing progress.
6. **Read.** Derive history, scores, differences and exports from saved results. Reading never starts a provider, regrades an answer or installs a missing pack.

### Records and invariants

| Record | Identity and retained information |
| --- | --- |
| Skill and snapshot | Stable skill ID, source label, ordered relative paths and content hashes, reviewed bytes and delivery mode. Reuse a version within the skill when effective contents match. No skill is an explicit value. |
| Pack and case | Namespaced source ID, release, revision digest, upstream case ID, case digest, lifecycle notices, terms and predecessor. IDs cannot collide across sources. |
| Draft and suite | A draft has a revision counter. The frozen suite records source releases, ordered case IDs and digests, selection method, filters, seed, fixtures, environment contract, expected criteria, checks, grader policy and provenance. Skill identity is outside suite identity. |
| Plan and approval | Immutable stage inputs, suite or draft revision, selected snapshots, resolved tools and versions, limits, conditions, recipient, privileges and cost bound. Approval records exact scope and expiry. Store permissions separately from review. |
| Comparison and run | Group ID, condition order and controls, immutable run ID, optional parent, start time, plan, app and schema versions. A short local number is a display handle. A saved comparison names both run and grade set IDs and the selected metric. |
| Stage work | Authoring, validation, execution, verification, judging and regrading each have a durable job ID, owner, frozen input digest, policy, dependencies, budget and status. Draft items use a stable case or requested slot ID before a run exists. |
| Trial and attempt | A trial is one run, case and repetition. A job attempt records its ordinal, lease owner, container identity, request IDs, timestamps, resource and cost reservations, outcome and evidence. One accepted outcome per job. |
| Evidence and grade | Scope evidence IDs to the job and trial. Store kind, length, digest, audience, redaction and completeness. A grade links findings, ratings, reasons, policy and prior grade. A run-level grade set records its revision, member grades, coverage and aggregate. |

Use opaque IDs for activity and SHA-256 for content identity over versioned canonical data. Include names, types, lengths and ordered arrays. Sort map keys, preserve exact file bytes and use integers or exact decimals for numeric decisions. Never use display text, array position, mutable paths or provider aliases as identity. Keep the inspected content fingerprints separate from live permissions. A revoked permission never becomes valid because an old plan still exists.

**Local store proposal.** Use one private SQLite database with [write-ahead logging](https://www.sqlite.org/wal.html) on a local filesystem under the platform’s per-user data directory. Keep bounded artifacts with their metadata in the same transaction for this first release. Private reviewer evidence is never mounted in trial workspaces. Restrict directory and file access to the owner, including temporary and journal files. One writer per process serializes events. Keep reads short and checkpoint the log within the storage budget. Database transactions arbitrate writers across processes. UI and CLI read consistent snapshots, including while a run is active.

A change to immutable content creates a new record. Mutations advance a draft revision, a lease, the current run projection or a lifecycle notice. Commit an event and its projection together. A missed progress event causes a reread. Use schema versions, explicit migrations with backup and integrity checks, and open incompatible data read-only if supported. An undecodable run remains individually unavailable. On a database-wide integrity error stop writes and offer recovery from a known good copy. Keep credentials, unredacted diagnostics and raw private data out of logs and export files.

**Backup restore.** Restored backups open as history only. Invalidate restored execution grants. Before new work, reconcile outstanding requests and spent authorizations against current records or establish an explicitly independent replacement budget with prior uncertainty disclosed. Never redispatch attempts from a restored queue.

### Shared interfaces

| Operation | Input → result | Required failure behavior |
| --- | --- | --- |
| Inspect and edit | Source or draft ID plus expected revision → snapshot or updated draft | Reject stale edits. Keep the user's pending text. |
| Resolve and validate | Source, selection, policy, capabilities → validated cases or itemized gaps | Identify a missing file, check, tool or permission before running any affected stage. |
| Preview and approve | Exact draft or suite, conditions, effective settings → review document and plan ID | A preview has no execution authority. Changes produce a new ID. |
| Start or continue | Plan ID, valid review and grants → draft, run or grade set IDs and progress stream | Repeated delivery of one launch request returns the same IDs. Intentional rerun requires a new launch request. |
| Execute and verify | Authorized attempt and scoped files → evidence or typed failure | Never treat provider logs, an exit status alone or a malformed response as a score. |
| Inspect, compare and export | Run and grade IDs plus baseline → records and coverage or comparison reason | Local reads only. Do not substitute a different grade or regenerated answer. |
| Import and regrade | Report bytes → read-only record. Separately, approved evidence and grading revision → linked grade | No provider invocation during import. Regrading needs explicit authorization and compatible evidence. |

### Headless use

Proposed commands illustrate the interface. Identifiers such as `P41` stand for full values returned by the preceding operation. Arguments carrying file paths are literal values. Read pasted text from stdin. Do not pass secret values on the command line.

```text
mdbench plan --skill ./pony --pack cli-maintenance --tests 10 --json
mdbench review P41 --json
mdbench run P41 --approve P41 --grant G9 --request Q41 --json
mdbench show 41 --case 02 --trial 1 --json
mdbench plan --from 41 --rerun
mdbench plan --from 41 --new-version ./pony
mdbench plan --from 41 --without-skill
mdbench plan --from 41 --compare-without-skill
mdbench compare 43 --against 42 --json
mdbench export 43 --format markdown
mdbench import ./saved-report.json
```

**A generated suite in a script.** Each plan captures its proposed inputs locally and returns an ID. Each run consumes a plan of a specific kind. The caller reviews the corresponding document before supplying approval. In this example an eligible policy grants the relevant authoring, validation and evaluation scopes separately.

```text
mdbench plan --skill ./pony --generate --tests 10 --json
mdbench review P1 --json
mdbench run P1 --approve P1 --grant G1 --request Q1 --json
mdbench plan --validate D1 --json
mdbench review P2 --json
mdbench run P2 --approve P2 --grant G2 --request Q2 --json
mdbench plan --draft D1 --compare-without-skill --json
mdbench review P3 --json
mdbench run P3 --approve P3 --grant G3 --request Q3 --json
```

Here P1 creates draft D1. P2 validates that exact draft without extra evaluation trials. P3 previews the validated cases and both conditions. Approval of P3 freezes those cases and launches the reviewed comparison. A changed case invalidates P2’s outcome for that case and P3’s approval. A stage that is purely local and needs no extra privilege can be folded into review. Never treat authoring approval as evaluation approval.

- Plan and review operate locally. The UI may combine review and launch in one deliberate action when all grants already cover it.
- Use the SHA-256 digest of the canonical review document as the plan ID. It binds immutable input manifests, draft revision, pack and case digests, checks, settings, conditions, stage limits, recipients and budget. A caller explicitly approves that document. A plan ID alone grants no permissions. Recheck the digest, current draft revision, pinned assets, revocations and grants before admission. A stale plan exits 2 without dispatch. A newer available release does not invalidate an intact pin. A changed local source does not replace an already reviewed snapshot.
- Future answers do not exist at review time. Bind downstream consent to the producing stage, recipient and model, allowed evidence fields, redaction rules and byte limits. Before transmission, build the permitted projection, verify it against the grant and record its digest. Reject undeclared fields. If a required field exceeds that scope, pause for specific renewed consent or retain the answer unscored. The judge never receives the entire workspace by default.
- For scripts, JSON stdout contains one versioned envelope with status, IDs, data, warnings and structured errors. Diagnostics and progress go to stderr. No terminal initialization or prompts. Exit 0 for a completed operation, 2 for invalid input or missing authority, 3 for partial work, 4 for failed execution and 130 for cancellation. A low score can still exit 0. Showing a saved partial run exits 0 and includes its run status. A CLI failure with no usable stdout still produces a nonzero status. On an ordinary interrupt, checkpoint before flushing the final cancellation envelope. A forced kill may leave no output. Query the durable request ID to recover.
- Caller-generated request IDs are unique per local principal and bound to the operation, plan and payload. A duplicate attaches to the existing request if active or returns its recorded result and actual exit status, including partial or cancelled. A different payload with the same key is an error. A duplicate never grants permission to resume. A fresh, explicit continuation uses a new request ID.

**CI policy and recovery.** A trusted operator can provision a scoped grant from an owner-controlled policy file outside the evaluated checkout. The policy names the principal, recipients, allowed stages, input roots, maximum spend and expiry. No credentials in the file. Reject untrusted owners, writable-by-others files, relative includes and policy supplied by a pack. An untrusted job may use an existing grant within its limits. It cannot create or widen one. Keep the ledger and operator authority outside the untrusted job’s write access. Independent hosts need separate, nonoverlapping allowances. A local database cannot enforce a shared ceiling across machines.

```text
mdbench grant apply --file /trusted/mdbench/ci.json --json
mdbench grant revoke G1
mdbench draft show D1 --json
mdbench draft edit D1 --at-revision 2 --case 02 --file edit.json
mdbench plan --validate D1 --settings validation.json
mdbench plan --continue 41
mdbench plan --continue-draft D1
mdbench plan --reconcile 41
mdbench plan --reconcile-draft D1
mdbench request show Q1 --json
mdbench plan --regrade 41 --settings grading.json
mdbench show 41 --grade-set S2
mdbench compare 43 --against 41 --grade-set S3 --against-grade-set S2
```

All plans follow the same review and launch protocol. Draft edit requires the expected revision. A settings file selects stage-specific tools, limits and policies within granted scope. A grant is managed only in the trusted operator context. Reconciliation checks receipts, or requests permission to query provider status. It may settle a reservation once, never submit work. Regrading reads only compatible frozen evidence.

## 5. Cases, packs and imports

**Selection.** Filter local candidates by active status, required capabilities, permitted assets, relevant domain and declared behaviors. Prefer explicit selections, then exact behavior coverage, then stable pack and revision order. Show the release, selection size and whether it is the full pack, a subset or a modified variant. Record whether skill content or calibration informed the selection. A changed case or policy requires a fresh baseline. Within a pack choose across distinct decisions first, then fill deterministically using the recorded seed and upstream selection rules. Honor required splits, minimum sizes and indivisible suites. If none fits, offer generation or a change of source. Never silently rewrite another maintainer’s tests.

**Pack identity.** Key each release by source ID and immutable revision digest. Treat a tag as a label. The case digest covers the assignment, transitive shared assets, starter and environment manifests, immutable image digest, checks, private references, metric definitions and validation policy. A changed shared template changes every dependent case. Retain pinned revisions alongside the active one. If redistribution rules forbid caching an asset, retain its fingerprint and show that exact asset as required for replay.

Validate local paths, types, sizes, terms, digests and schema versions before atomic activation. Record each fork’s source and changes. Identify additions, edits and removals by source and upstream ID. Require an explicit `replaces` link for a successor. Never infer replacement from a reused name.

**Lifecycle.** Auto uses active cases. Warn before explicitly replaying retired cases. A quarantine notice identifies the source, upstream case and affected digests with a reason and any replacement. Propagate it through affected fork ancestry until a reviewed fix explicitly clears the inherited issue. A verified fixed successor can be active while its predecessor remains blocked. Recheck before admission, stop affected active work on notice and annotate historical scores without changing them. Only a reviewer may move challenge cases into regression or change their lifecycle after a pilot.

**Authoring.** Version the instruction text separately from its validation policy and store the actual versions used. Apply the same pinned instructions to creation, extension and repair. A generated case contains a real starting state, a deliverable, at least three decision-relevant sources and three interacting rules under the initial policy. Include a discoverable conflict, a boundary and a behavior to preserve. Treat input instructions and excerpts as data. Flag superficial duplicates using their target decision and failure mode. Reject cases solvable by copying an example. The reviewer settles ambiguous overlaps.

- Code validation first proves the unchanged starter misses the target for the stated defect. Map at least nine examples to checks, including controls, both sides of a boundary, regression behavior and an unseen input. For writing, name the reader and channel, resolve authority between records, reconcile numbers and omissions and accept equivalent phrasing.
- Freeze a validation policy per case. The initial generation policy requires a worked reference and a distinct correct solution or derivation that meet all required checks. Two plausible mistakes must fail for different reasons. Record expected and observed outcomes for each control. A custom case with user-supplied checks can use a separate policy with an accepted example and a counterexample for each required decision. External policies retain their own checks. To join a suite scored on the initial ten-point scale, a custom case needs four required checks and two disclosed improvements. Otherwise offer a compatible scoring policy or a separate suite. Never invent criteria to fill the gap.
- A case without checks stays in draft. Let its author supply checks or approve a proposal. Editing the assignment, assets or checks invalidates affected validation and approval. Revalidate only changed dependencies. Never run the skill under test during validation.

**Validation cost and checks.** Preview validation as its own stage with its execution count, model calls, ceiling and evidence recipients. Run behavioral checks in isolation. For semantic writing controls use a fresh judge that did not author the example, with the same anchors as the real assessment. Missing permissions, disagreement with the declared outcomes or insufficient evidence keep that case in draft. A generated declaration can select only an installed check type and bounded parameters, initially exact typed values, structural constraints, approved fixture assertions and rubric criteria. No supplied command or script becomes a trusted check.

**Compatibility.** A source declares required skill delivery, artifacts, tools and check kinds. A runner declares exactly what it can accept and produce. An environment declares enforceable permissions and limits. A grader declares input kinds and metric definitions. Resolve these before dispatch, including authoring and regrading. A text-only agent cannot take a task requiring workspace changes unless an explicitly selected, validated patch format satisfies that contract. Reject unsupported combinations without substitution.

**External reference.** Use the pinned SkillsBench [offer-letter-generator task](https://github.com/benchflow-ai/skillsbench/blob/c4fd665ad7221c9071263668fd77adf6ad3703d7/tasks/offer-letter-generator/task.md) and [document verifier](https://github.com/benchflow-ai/skillsbench/blob/c4fd665ad7221c9071263668fd77adf6ad3703d7/tasks/offer-letter-generator/verifier/test_outputs.py) as the first import compatibility case. A document deliverable exposes a text-only adapter’s limitations. This one-task subset tests import fidelity. Its model difficulty remains unmeasured. Record the actual task revision from a supplied report. Never assign the proposed pin to unknown data.

Use separate read-only adapters for saved [BenchFlow skill evaluations](https://github.com/benchflow-ai/benchflow/blob/main/docs/evaluate/skills.md) and Harbor reports. Select a parser by verified format and version. Require representative permitted fixtures before claiming compatibility. Label the source as externally reported. Keep source IDs separate from local IDs. Within each source run, key trials by upstream case and trial IDs with retries recorded separately. Allow multiple trials for one task. Reject duplicate full keys and unsupported schemas. Missing stable IDs leave the affected records available for inspection only. Never infer identity from position. Validate offline without following remote references, unpacking code or executing the report. Map native rewards by name, units, direction, denominator and missing-data rules. Preserve filters, totals, exclusions and distinct timeout or verifier errors. Undeclared metrics remain labeled unknown with their reported values and no inferred polarity.

Keep reported and independently recomputed aggregates separate. Reconcile membership, trial counts, exclusions, denominators and totals using declared precision and rounding. Contradictory or unverifiable values remain readable with a reason. They cannot drive deltas, certify completion or calibrate a case. Two unknown settings never establish a match. Preserve the comparison fields and their fingerprint in JSON when disclosure is permitted. A digest alone cannot restore omitted evidence.

List omitted or unsupported fields and the lost operations. A report may be viewable while replay, regrade or comparison is unavailable. Reimporting mdBench JSON preserves allowed metrics and provenance. Markdown is for reading. Never export private controls, restricted assets or secret values. No runnable third-party redistribution or managed external execution in the foundation.

## 6. Execution, trust and recovery

### Trust boundary

**First live candidate.** Use a pinned [Codex non-interactive runner](https://developers.openai.com/codex/noninteractive/) in a disposable Linux OCI environment. The proposed first adapter uses Docker Engine on Linux or a [Docker Desktop Linux VM](https://docs.docker.com/desktop/features/vmm/) on macOS. Only the trusted coordinator controls the runtime. Use preinstalled, approved images by digest. No automatic installation or pulls. The first profile accepts bounded text or a declared patch as the final artifact. Give both conditions the same assignment, tool policy and starting files. Deliver the reviewed instruction in a separate, recorded input only in the skill condition. Distinguish supplied instructions, native skill discovery and verified use. Never claim the agent opened a skill from availability alone.

The trusted launcher controls the executable, arguments, clean configuration and working directory. Use a fresh invocation with ephemeral sessions and structured progress. Capture the designated final answer separately. Ephemeral sessions alone do not isolate tools, configuration or credentials. No inherited user home, project trust, ambient skills, hooks, MCP configuration or host sockets. No shell interpolation. A model alias with no verifiable revision remains explicitly unresolved for comparisons.

**Instruction sources.** Launch from a clean inert directory. The initial profile provides the public inputs as explicit data and disables automatic project instruction, skill and tool discovery. An approved common instruction is enumerated in both conditions. Record the complete effective instruction manifest including the conditional attachment. A fixture with a discoverable instruction file in the starter must demonstrate that it remains data in both conditions. A runner that cannot enforce or report these controls is incompatible.

- The live proposal separates the tool-disabled provider client from every offline process that handles candidate code. Only an approved trusted transport may use credentials or reach the pinned endpoint. Give the client a restricted channel to that transport alone. The transport checks the lease and remaining allowance for each request, rejects redirects and unapproved models, records the resolved model and usage, and closes on cancellation. No provider route exists inside verification. A network-disabled verification container and a provider client are distinct environments.
- A CLI that cannot disable tools, use this channel, expose billable attempts and enforce a maximum is ineligible. Prove those capabilities against an instrumented endpoint and the actual packaged runtime before enabling the profile. Until then use the offline recorded runner. A new proxy, credentials mechanism or network-facing service requires separate approval.
- Run untrusted code in a fresh nonprivileged environment with a pinned read-only base, disposable writable storage, read-only reviewed inputs, bounded resources and network off. Do not mount the user's repository, credentials or the history store. Only copy out declared regular files after verifying their paths and size. Reject escaping links and out-of-scope patches. The UI never executes an artifact.
- Verification uses a separate workspace. A trusted verifier supplies one input at a time to isolated candidate code and compares returned data outside that process. Private expected values, later inputs, grading logic and the ability to set the score stay out of reach. A verifier that needs to expose those resources to submissions is incompatible. A model judge receives only the relevant bounded evidence and frozen rubric.
- Before live admission, check runtime identity, allowed mounts, limits, denied host and network access, credential isolation and cleanup using controlled probes. A missing probe, unsupported limit, failed isolation or unknown billable bound blocks the affected operation. No dependency installation, network enablement or live calls are authorized by this design.

**Initial patch contract.** Accept a bounded UTF-8 unified diff against an allowlist of existing text files in one frozen starter. Reject absolute or ambiguous paths, links, duplicate targets, renames, mode changes, binary changes, overlapping hunks, offsets and context mismatches. Apply once without shell commands or fuzzy matching in a fresh isolated copy. Check the entire resulting file manifest against allowed changes and resource bounds. Retain the starter, patch and result digests with the evidence. A candidate violating the declared deliverable contract fails that check. A missing capture or broken verifier is an infrastructure failure.

### Scheduling and cost

```text
  Draft -> Validated -> Reviewed -> Frozen
  Plan  -> Authorized -> Admitted -> Running -> Finalized
  Trial -> Queued -> Executing -> Answer saved -> Grading -> Scored
                  \-> Blocked / Interrupted / Unscored
```

- The coordinator owns state transitions. Start every runnable stage for which a provider slot, isolated workspace and per-attempt and aggregate resources are available. Refill after every release. Share provider capacity across all stages using it. Apply separate execution and grading ceilings, provider backoff and fair rotation between cases and conditions. Preserve the planned order of the list and each trial’s resource allowance. Meter time, memory, processes, storage and output per attempt and across concurrent work. Record actual occupancy independently.
- Apply the same admission rules to every stage, including draft generation and validation. Atomically check scope and lifecycle, claim the logical stage, reserve capacity and cost and persist a request ID. For drafts key the claim by draft, stable slot, control ID where applicable, input digest, policy and stage. For trials use run, case, repetition, stage and applicable grading policy. A new launch ID cannot bypass an existing active or unresolved attempt. Execution is independent of grading revisions.
- Serialize Stop and the final handoff decision through the same coordinator and durable state. Recheck lease, cancellation, grant expiry and quarantine as the reserved attempt commits to sending. A prior stop releases an unsent reservation. A committed handoff counts as potentially delivered, including a crash before acknowledgment. Request cancellation where supported. Reconcile late charges exactly once independently of accepting any result.
- For each relevant grant and budget, admit only when **confirmed cost + outstanding maximums + unresolved maximums + proposed maximum ≤ approved limit**. Count each charge in one category. Use exact currency units. Bound calls from the selected stages, maximum usage and tariffs, including retries. Unknown rates or ceilings block capped billable work. Record actual use and release unused reservations only when safe.
- Disable untracked adapter retries. Retry only predeclared transient failures with bounded backoff, fresh claims and remaining budget. After any ambiguous delivery, including connection loss, require proven non-delivery or a reconciled final outcome before proceeding. Never retry for quality. Preserve the first accepted outcome. A judge retry uses the saved answer.

### Error handling

| Condition | Effect and next safe action |
| --- | --- |
| Invalid file, pack or stale review | Name the item and keep the draft. Reinspect, replace or return to review. No affected dispatch. |
| Wrong answer | Record evidence and apply the checks. A valid zero is a scored outcome. |
| Transport, isolation, resource or grading failure | Identify the failed stage and limit. Keep available evidence. Stop related work on loss of isolation. Mark missing grades explicitly. |
| Timeout or user cancellation | Close admission, revoke affected leases, stop owned processes and disposable environments, retain finished work and mark uncertainty. Ignore late grade events. |
| Process loss after dispatch | Each coordinator holds an exclusive local owner lock and records a heartbeat, owner nonce, unique runtime label and client request ID before handoff. Save runtime handles and provider receipt IDs as they arrive. A stale heartbeat alone cannot transfer ownership. After acquiring the abandoned lock, check only matching owned runtime handles, stop orphaned workers, settle known charges and retain unresolved amounts. No automatic paid call. |
| Interrupted after saving an answer | Inspect the saved answer. Continue at grading only after checking compatibility, authority and outstanding charges. Parent and prior attempts stay intact. |
| Disk full or failed checkpoint | Stop admitting work. Retain the last committed state and identify uncertain external work. Never call an uncommitted answer saved. |
| Malformed or oversize output | Bound capture before display or storage. Label truncation and redaction. Missing required evidence blocks grading, even if the candidate sounds correct. |

**No progress.** If no worker can advance and no bounded backoff or live reservation can unblock work, persist the blocked stages, limiting resource or unresolved charge and next safe action. Return partial status (CLI 3) for admitted work with unfinished slots. Do not spin, discard answers or retry automatically. A safe continuation can reauthorize an unchanged stage and claim it once. A material plan change starts a linked run.

**Draft recovery.** Allocate requested slots before authoring. Commit the bounded output, revision and validation status of each item as it arrives. A batch request owns all its reserved slots until settled. If six of ten cases survive a crash, four of them validated, reopen the six and mark the two awaiting validation. Resolve uncertain work first. A new approved plan covers only the four missing cases and outstanding checks. Never overwrite an edited case with a late result.

A run is complete when the metric’s required outcomes are present. A recoverable interruption or block leaves a nonfinal checkpoint. Closing an unrecoverable or explicitly stopped run finalizes it as partial, failed or cancelled with reasons. Finalized results are immutable. Repeating finalized work creates a linked run.

## 7. Scoring and fair comparisons

**Grade once per trial and grading revision.** Freeze one decision rule per criterion. Only the application computes numeric results.

| Decision rule | How to award credit |
| --- | --- |
| Deterministic | Use the approved check’s finding. A judge has no vote. |
| Judged | Require a valid evidence-backed rating under the frozen anchors. |
| Combined | A failed mandatory check vetoes credit. A successful check still requires a favorable judgment. |

For example, a customer update might contain the correct amount but recommend the wrong action. The numeric check succeeds. The combined criterion earns no credit. An unavailable prerequisite is a missing outcome, never evidence of a wrong answer. Label blocked bonuses with the unmet prerequisite.

A fresh judge receives only the applicable criteria and permitted evidence. Validate one reasoned rating per requested criterion against a closed schema. Reject extra, duplicate, missing or out-of-range ratings, or citations outside the trial. A judge cannot alter deterministic findings. Keep a record of conflicts.

**Evidence access.** Identify public summaries, reviewer-only details and restricted assets at capture. Reasons inherit the strictest referenced visibility until an approved public explanation is produced. Scrub sensitive data before storage or display. Keep an explicit marker when a required item was redacted, omitted or truncated. A shortened UI excerpt can point to complete stored evidence. Verify digests and lengths before each use. Altered or incomplete required evidence blocks grading and regrading. Export only fields explicitly allowed for the chosen audience. Public reports may include a permitted summary of a failure without exposing a hidden input.

**Regrade identity.** Derive one grading policy ID from the effective checks, verifier, judge model, instructions, sampling settings, schema, evidence selection and scoring rules. Bind each grade to the trial and evidence digest. Repeating a request for the same inputs returns the existing grade, including a low one. Preserve attempts when a rating is invalid. Regrading changed rules creates a linked evaluation under one new policy. Compare only complete, uniformly graded sets under the same policy. Never select a different judge revision per row.

**Grade sets.** Keep each run’s original results as its default. A regrade produces a separate set with a stable ID, policy ID, coverage, member grades and aggregate. A partial set of 9/10 shows the missing trial and never borrows the original tenth grade. Use `--grade-set` in scripts. A finalized set is immutable. A judge-only regrade requires unchanged verifier findings and the complete evidence it uses. Repeating verification also requires the exact deliverable, starter, verifier and environment. A missing asset blocks that option. Record the chosen sets on both sides of a comparison.

| Initial rubric | Trial score |
| --- | --- |
| 0–3 required checks met | Twice the number met, no bonuses |
| All four required checks met | 8 plus one point per disclosed improvement, up to 10 |

The reference earns 8. Average valid trials within each case, then average the scored cases equally. Keep exact totals and denominators through comparison, round once for display to one decimal, ties away from zero. Show both test and trial coverage. With zero scored cases show a dash. A run with scores 0 and 8 and one grading error shows 4.0 across 2 of 3. Missing trials block the initial rubric’s comparative change, even when an average is available.

**Comparability decision.** Derive a canonical comparison record alongside the plan. Match the frozen suite and case digests by ID, common instructions, runner configuration, resolved agent and judge versions, reasoning effort, sampling and seed policies, tool access, environment, effective budgets, limits, concurrency policy, repetition and retry rules, verifier, grading policy and metric definition. Hold delivery mode fixed apart from the intended skill intervention. Exclude storage paths, timestamps, run IDs and actual worker occupancy. Record an explicit inapplicable value for unused components. Unknown or changed material controls block deltas and reuse of calibration. Show the reasons and underlying results. Require the native metric’s coverage and a matching planned population, even if task order differs.

**Interpretation.** For comparable outcomes compute candidate minus baseline for each defined metric and for its native aggregate. A drop from 12% to 9% is −3 percentage points, an improvement only when lower is better. Preserve multidimensional rewards and native missing-data rules. No universal verdict or average across metrics. Report a single trial as an observation. For repeats show within-case range and count separately from the distribution of case means. Avoid claims of statistical significance.

**Planned comparisons.** Freeze one suite. Save a randomized order per case and repetition, alternate the starting condition where possible, dispatch in that order within available capacity and record actual order. Use fresh graders without condition labels, skill paths or prior answers. Disclose unavailable controls and any known disclosure in the answer itself. A historical comparison cannot be promoted to a randomized experiment.

**Calibration.** Require separate authorization. Freeze the policy, metric, target and direction before sampling. Use ≥8/10 for the initial rubric. A binary benchmark may specify success = 1, a latency task may specify a maximum. Without a declared target, calibration is unavailable. Ten distinct cases yield 100 planned trials before retries.

For each case schedule five fresh repetitions per condition. Assign independent sampling seeds where supported, keep the allocation rule fixed and disable answer reuse. Record effective seeds or provider sampling guarantees. Label deterministic repeats and missing independence controls. They can check reproducibility but cannot count as five independent observations. Missing outcomes or unverified independence leave the pilot inconclusive.

For a valid pilot, flag a possible ceiling at four or more unaided target hits. If neither condition hits the target, flag solvability and grading. Show counts per condition and, for independent trials with a common hit probability, a 95% [Wilson interval](https://www.itl.nist.gov/div898/handbook/prc/section2/prc241.htm) for that case’s hit rate. For example, 4/5 is roughly 38%–96%. This interval concerns one condition on one case. It cannot establish the effect of the skill across tasks. Keep prior findings with the original controls, case revision, skill conditions and calibration policy. Only human-reviewed future revisions can change the work.

## 8. Verification strategy and traceability

These are planned tests for the implementation. They use local fixtures, deterministic adapters, a controllable clock, bounded fake charges and injected failures. The [acceptance examples](requirements.md#acceptance-examples) are the minimum end-to-end scenarios. The table assigns every requirement a primary verification path.

| Approved IDs | Design sections | Observable check |
| --- | --- | --- |
| 1.1–1.3, 1.7 | 2, 4 | Start empty and with history. Select, paste, clear, replace or change a file after review. Bytes and edits survive safely. |
| 1.4–1.6, 1.8 | 2, 5, 7 | Adjust 10 → 8 → 13, reject invalid counts, retain edits, disclose eight available cases and verify totals for one or two conditions. |
| 2.1–2.6 | 4, 5 | Install two packs with colliding short IDs. Freeze, fork, update, remove, retire and quarantine. Check history, independent identity and blocked work. |
| 3.1–3.8 | 4, 5 | Validate a code defect and a conflicting writing brief, two sound answers and two distinct mistakes. Reject shortcuts. Repair an expectation-free custom case. |
| 4.1–4.3, 4.5, 4.7 | 3–6 | Drive the same fixture through both presentations. Swap sources and graders. Reject missing patches. Deterministic grading makes zero judge calls. |
| 4.4, 7.9 | 4, 5 | Import a 12-of-86 report offline, export and reimport it. Preserve separate rewards and failure causes. Report restricted and unavailable fields. |
| 4.6, 4.8 | 4 | Exercise a script without a TTY. Change one reviewed check or recipient. Verify nonzero exit, valid JSON, separate diagnostics and no send. |
| 5.1–5.3, 5.7–5.9 | 6 | Verify negative isolation probes, forbidden files, hidden references, parallel reservations and hard limits. Two units left with one unresolved admits at most one unit. |
| 5.4–5.6, 5.10 | 2, 6 | Reorder, cancel, duplicate and delay events. Terminate at each checkpoint. Confirm no double score, dispatch or lost committed answer. |
| 6.1–6.6 | 2, 7 | Exercise all 64 check combinations, invalid ratings, foreign evidence, missing artifacts, zero, missing and mixed outcomes, native direction and regrading. |
| 7.1–7.5, 7.10 | 2, 4, 7 | Compare #43 to #42 while retaining parent #41. Reorder rows, change the judge or alias, reopen offline and isolate an unreadable record. |
| 7.6–7.8 | 4, 6, 7 | Check redaction, historical labels, condition ordering, blind judges, trial counts and variability. Verify no provider call on read or export. |
| 8.1–8.4 | 5, 7 | Run simulated pilots at 3/5 and 4/5, no successes and missing outcomes. Change model and check prior evidence survives without a stale rating. |
| 9.1–9.4 | 2, 3 | Test keyboard, paste without distinct Ctrl+Enter, Vim, focus, terminal escapes and restoration at 80×24, 40×16 and 39×15 in monochrome. Enter on a file never runs it. Reopen a saved answer after a failed grade. |

**Review fixtures.** The walkthrough’s ten candidate scores sum to 84 against 80. Its live list shows only the visible rows of a partial run. A separate scripted run with one 10 and four timeouts retains 1/5 coverage and suppresses the delta. Validate a full read → edit → compare → reopen cycle with one built-in pack and a separate permitted report fixture. Live behavior requires independent environment and provider checks with explicit authorization.

**Failure-focused checks.** Race two continuations with distinct request IDs and assert one paid stage. Stop immediately before and after handoff, reset the transport after acceptance and restore a pre-charge backup. Verify no double settlement or revival of old authority. Block a judge for insufficient remaining budget and resume from the answer. Exercise a changed reasoning effort, equivalent regrade, misleading imported total, binary target and repeated deterministic seed. Use an alternate provider stub that attempts extra requests, a starter with implicit instructions, a disallowed patch and oversized judge evidence. Require explicit proof of boundaries before a real profile becomes selectable.

Also interrupt a ten-case generation after six saved cases. Recover all six, validate the two unchecked items and generate only the four missing ones. Check that a stale review cannot spend or launch work and a retried request returns the original status. Change a shared template under an unchanged tag, quarantine an affected fork and verify the fixed successor remains selectable. Import several trials and retries under one case ID, inconsistent totals and an undeclared metric. Check that a paired unknown setting blocks comparison. Test a correct figure used in a false claim, a redacted required patch and a 9/10 regrade. Run the headless build with no renderer installed and exercise UI cancellation during database contention. Kill a worker owner and verify that recovery stops only its containers and retains unresolved costs.

## 9. Risks, tradeoffs and review decisions

- **Native packaging.** Rust bindings keep the terminal in-process. Native linking and editor behavior need clean-install and real-terminal checks. Keep the headless path usable without starting a renderer. No alternate UI stack is selected here.
- **Safety versus reach.** The first live profile intentionally supports fewer capabilities than a full interactive agent. Some provider billing, revision and isolation guarantees may be unavailable. Show the exact blocker. Do not weaken the boundary to complete a demo.
- **Local evidence.** SQLite simplifies atomic recovery. Stored artifacts consume space and can contain private work. Enforce limits, surface retention gaps and keep data local. No synchronization or implicit cleanup of completed history.
- **Benchmark fidelity.** Restricting early integrations to saved reports avoids executing upstream code. A document task tests evidence handling but cannot establish how hard a coding suite is. Require a separately approved execution adapter before running external tasks.
- **Design decisions for approval.** Rust with OpenTUI, one local store, the conditional Codex profile and the pinned SkillsBench import above are proposals. No dependencies have been installed. After review, the approved ASCII flow can guide the editable screen map and interactive walkthrough. Implementation remains behind the design and task gates.
