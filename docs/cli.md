# Local CLI review

Run from the mdBench source tree with `cargo build --locked`. The examples use the resulting `target/debug/mdbench` binary on your path. The current development build verifies the bundled pack in the source tree against its pinned revision.

```sh
mdbench plan --skill ./pony --json
printf '%s\n' 'Keep changes small.' 'Retain existing flags.' | mdbench plan --skill - --tests 3 --json
mdbench plan --without-skill --pack cli-maintenance --json
mdbench plan --skill ./pony --compare-without-skill --trials 2 --json
mdbench review "$PLAN_ID" --json
```

Use the full `ids.plan` returned by `plan`. Both commands work locally and never launch trials. A plan records the reviewed files, selection and settings. Replacing the original file leaves this copy intact. The default is ten distinct tests, one trial per test. Choose a positive count with `--tests`. The bundled pack currently has ten cases.

Files resolve literally inside the current directory. To work elsewhere, set `MDBENCH_INPUT_ROOT` to the physical absolute directory containing the inputs and settings. Relative paths then start there. Absolute selections must stay within the same root. Use a Markdown file, a directory containing SKILL.md, or pipe text to `--skill -`. Links, traversal, shell expansion and implicit attachment discovery are unsupported. History uses `$HOME/.mdbench`. Override it with `MDBENCH_HOME` pointing to a private absolute directory with an existing physical parent.

The response includes the saved suite, case assignments and public checks. Inspect `data.inputs` for verified sizes and digests. Skill contents, private fixtures and the original filesystem path stay out of the response. Supplied text is untrusted even after JSON decoding. Quote it before printing to a terminal.

For custom stage limits, save the complete `data.review.settings` object as JSON, edit it, and pass it to `--settings FILE` on a fresh plan. Costs and budget are integer charge units. Keep credentials outside settings. The maximum attempts include retries, and the budget remains a separate ceiling. The recorded runner simulates local trials. Providing settings never grants authority to execute or spend.

## Review at the keyboard

With the [terminal build](build.md), open a skill. Choose **Create tests** for [model authoring](#create-tests-from-a-skill) or **Review tests** for recorded work. Use
+ or − to change the count, Tab to enter it directly, C to compare with the
no-skill baseline, or P to change packs. Enter opens a test. E shows Expected
inside the test and edits the selected row on the list. A adds a row. Use Tab
through the fields to Save. Changes stay in memory until you leave this draft.
Edited rows need new checks and validation before they can be scored.

S shows the plan. T sets trials per test, W sets workers (or `auto`), and L
loads a complete settings file. R starts the reviewed local simulation if an
exact grant is valid. Otherwise read the full scope, then Tab to Approve and
press Enter. Cancel is selected initially. Recorded answers illustrate scoring
and do not measure the supplied skill.

### While a simulation runs

Enter opens a trial. T and E show the assignment and expectations. A shows
attempts. O opens a saved answer even if scoring stopped. Esc returns one level
at a time. From the running list, Esc offers to stop and save, with Cancel
selected to keep running. Ctrl+C stops directly.

On an interrupted run, K previews the eligible trials across all conditions.
Z reviews outstanding requests before checking local receipts. It never sends
a second attempt. X closes the group with partial results. A stopped trial
with no usable answer or safe retry can remain unscored after continuation.

### Compare saved work

C picks a baseline or prepares a new paired run. Only the new run requires
approval. A compatible parent is selected when you reopen a version. Deltas
are candidate minus baseline. P inside a test opens the prior answer. Tab on
the list and Left or Right switch conditions in a planned group. Use [ and ]
inside a test to change repetitions.

G shows original grades, saved revisions and their coverage. On an eligible
judged simulation, Regrade offers the other recorded judge. Review the
judge-only request before approving it. R prepares a rerun with saved bytes.
V chooses replacement instructions for the same tests. M returns to Main.
Use ! to inspect a case notice or missing assets.

## Script contract

With `--json`, stdout contains one JSON object with `version` equal to 1, `status`, `ids`, `data`, `warnings` and `errors`. Each error has a stable code and a remedy. Diagnostics go to stderr. A broken stdout stream can prevent delivery of the envelope.

| Exit | Status | Meaning |
| --- | --- | --- |
| 0 | complete | The requested operation completed, including inspection of a partial run. |
| 2 | invalid | Correct the inputs, approval or permissions. |
| 3 | partial | Some requested work could not complete. |
| 4 | failed | Operation or output failed. |
| 130 | cancelled | The user interrupted the operation. |

## Packs and drafts

```sh
mdbench pack add ./local-pack --json
mdbench pack list --json
mdbench plan --pack example/source --skill ./pony --tests 3 --json
mdbench draft show "$DRAFT_ID" --json
mdbench draft edit "$DRAFT_ID" --at-revision 1 --case 02 --file edit.json --json
mdbench pack update ./local-pack --json
mdbench pack remove example/source --json
```

Use the manifest's source name to select an installed pack. Auto considers compatible recorded cases from active packs. The bundled source is reserved and appears on first use. A restricted pack requires its original files via `--pack-root DIRECTORY` during planning and review. Removing a source preserves its pins, drafts and previous plans. Current headless planning supports the recorded verifier with validated controls.

Each edit must name the current revision. Case numbers start at one. A custom file can be as small as `{"assignment":"Handle duplicate rows","setup":"Two rows share a key"}`. Add optional `expected` text and lists of `checks` and `improvements`. Incomplete edits remain drafts until validated. Other edits use `--add ID --file FILE`, `--remove INDEX`, `--case INDEX --replace UPSTREAM_ID` or `--tests COUNT`. Inspect an earlier revision with `draft show ID --at-revision N`. Its old review remains readable and stale for launch.

For a lifecycle notice use `pack retire --file /absolute/notice.json` or `pack quarantine --file /absolute/notice.json`. The file must contain `case` (the complete case revision returned by pack installation) and `reason`. Use an owner-only regular file in a private directory outside the input root and working directory. Run from a trusted local operator session. Never provision authority in a shared job or rely on environment flags to isolate processes with the same OS account. Current notices exclude cases from fresh selection and identify affected records. A quarantine also blocks admission through affected ancestry.

## Local simulation grants

A grant permits the offline adapter to use a reviewed snapshot. Review the plan before granting it. Run the following commands in the trusted local session that owns the history folder.

```sh
mdbench review "$PLAN_ID"
mdbench grant template "$PLAN_ID"
```

The template prints JSON with expiry zero. Store it in a new private file under `$MDBENCH_HOME/operator` (by default `$HOME/.mdbench/operator`). Keep that directory at mode 0700, the file at 0600, and both outside the project, pack and input roots. Set only `expires` to a future UTC Unix timestamp in seconds. In JSON mode, extract just `data.policy` from the template response.

```sh
mdbench grant apply --file "${MDBENCH_HOME:-$HOME/.mdbench}/operator/local.json" --json
mdbench grant revoke "$GRANT_ID" --json
```

The template binds the full plan, reviewed root fingerprints, user ID and local history partition. The offline profile permits the reviewed local stages with a zero spending ceiling. Only a judged plan can request the recorded judge. Copying the database to a new file or switching accounts prevents grant reuse. Revocation releases reservations before handoff. The installation identifier and local file identity cannot establish a unique physical host. Do not clone allowances or share a budget across machines.

Detected CI jobs are refused direct access to local history, including grant management. A process can change its own environment. Keep policy, history and grant authority outside the job’s OS permissions. The [two-host CI check](verification.md#two-host-offline-ci-check) covers supervised, zero-cost offline requests on the tested Mac and Linux profiles. General CI dispatch remains disabled.

## Save and inspect a simulated run

```sh
mdbench run "$PLAN_ID" --approve "$PLAN_ID" --grant "$GRANT_ID" --request example-1 --json
mdbench request show example-1 --json
mdbench list
mdbench show 1
mdbench show 1 --case 02 --trial 1 --json
```

Use a fresh request key for new work. Keep the key for recovery. The same key and inputs return the same run IDs and recorded status. Changing the inputs under an existing key fails. Looking up a request or inspecting a run starts no trials. The sample number 1 stands for a local history number. A full run ID works too.

The current simulation uses predetermined sample patches and synthetic verifier results. The output exercises the analysis and storage path. It cannot tell you whether a skill helped. Comparisons create a run for each condition with a common suite. A launch freezes all conditions and slots together. Later draft edits affect future launches.

The summary reports scores in review order, the average of scored test averages, and coverage. A dash indicates an unavailable score. Use the focused trial view to inspect permitted output, attempts and check findings. The displayed output is untrusted text. A saved answer can remain available even if grading failed.

## Workers

By default, the offline scheduler fills the available worker slots, subject to the host's parallelism and the reviewed aggregate resource limits. Use `--workers 2` on `plan` to lower the ceiling. The number of tests and repetitions stays the same. Inspect `data.receipt.capacity` and `data.receipt.peak` to compare permitted simultaneous work and observed occupancy. Results keep their review order even when a later case finishes first.

### Stop an evaluation

Press Ctrl+C or run `mdbench request stop example-1` from a second terminal.
The running command saves progress and exits 130 on cancellation. Inspect it
with `mdbench request show example-1`. Reusing its request key returns that
receipt. Completed grades remain visible. Unsent work is released and
unconfirmed deliveries keep their maximum charge reserved.

### Recover or close a run

Use the history number or the full run ID. Planning and review never start a
worker. After process loss, check saved receipts first.

```sh
mdbench plan --reconcile 1 --json
mdbench run "$CHECK_PLAN" --approve "$CHECK_PLAN" --request check-1
mdbench plan --continue 1 --json
mdbench review "$CONTINUE_PLAN"
mdbench run "$CONTINUE_PLAN" --approve "$CONTINUE_PLAN" --grant "$GRANT" --request resume-1
```

Set each plan variable to the preceding command's `ids.plan`. The receipt
check uses local records only. A live coordinator keeps ownership. An
unconfirmed delivery keeps its maximum charge reserved. Review outstanding
request IDs with `mdbench show 1`. Continuation requires a valid grant for the
original `ids.source_plan` and a fresh request key. The preview identifies
saved answers that need only grading. The original request keeps its exit status.

`mdbench close 1` closes the interrupted evaluation, including paired runs.
This permanently prevents continuation and keeps grades and outstanding
charges. For changed inputs, use `mdbench plan --from 1 --skill ./new/SKILL.md`.
Running a completed plan with a fresh key also creates a linked run.

### History recovery

An upgrade first writes a private, verified `before-v…db` backup. If the
upgrade fails, mdBench keeps the old history available for inspection when
SQLite can read it. A failed migration leaves a version-specific marker so
reopening the history does not fill the disk with duplicate backups. A
damaged record can be unavailable while neighboring runs remain readable.

The local history uses a separate `history.authority` file to detect old
database copies. Moving, restoring or changing these files can make history
read-only. An interrupted commit can recover a staged marker if it matches the
committed database generation. Keep the files together for investigation. Never copy an authority file to
try to reactivate a grant. Use a new private history for independent offline
work. Preserve outstanding requests and reconcile existing costs before
authorizing any new spending. Upgrading an older history invalidates its
grants. An old queue cannot resume under those grants.

The guard covers ordinary local copies and in-place restores. A privileged
rollback of the entire filesystem requires an independent source of billing
authority. The current local profile permits only zero-cost simulation.

### Try mixed grading offline

`mdbench plan --pack cli-judged --tests 1 --skill ./SKILL.md --json`
selects a recorded example. One rule combines fixture results with a review of
the patch. A second asks the judge to look for a doctest. Each rating includes
the quoted evidence and a reason. The judge cannot override a failed required
check. The regular CLI maintenance pack runs without a judge.

The operator template for this example includes `max_judgments`. Setting it
to zero demonstrates exhaustion of the local judge allowance. The evaluation
saves the patch and deterministic findings and exits 3. Issue a fresh grant for
the original plan with one judgment allowed, then use `plan --continue` as
above. The resumed worker grades the saved evidence without rerunning the test.
All answers and ratings in this example are simulations.

### Grade saved answers with another judge

For a completed `cli-judged` run, save the original plan's
`data.review.settings` object as `grading.json`. Change `judge.model` and
`projection.model` to `simulation-judge-v2`. This second recorded judge
deliberately disagrees with the first on a required check.

```sh
mdbench plan --regrade 1 --settings grading.json
mdbench review "$REGRADE_PLAN"
mdbench grant template "$REGRADE_PLAN" --json
# Apply the reviewed judging-only policy as described above.
mdbench run "$REGRADE_PLAN" --approve "$REGRADE_PLAN" --grant "$JUDGE_GRANT" --request second-opinion
mdbench show 1 --grade-set "$GRADE_SET" --case 1
mdbench show 1
```

The last command shows the original and lists available grade sets. Each set
uses one grading policy. Missing judgments stay empty. To finish a set after
exhausting the allowance, use a fresh grant and request key for its plan.
Repeating an accepted judgment reuses the score, including a low one.
Unchanged deterministic counts are scored under the selected policy.

Add `--reverify` to the planning command to repeat the recorded verifier
checks under approval. This requires all pinned starter and environment assets.
The default uses saved findings and intact evidence. Older plans without a
separate manifest digest need the original pack to authenticate the checks.
Neither mode executes the patch or contacts a provider.

### Compare saved runs

```sh
mdbench compare 3 --against 1
mdbench compare 3
mdbench compare 3 --against 1 --grade-set "$NEW_SET" --against-grade-set "$BASE_SET" --json
```

The first command selects a baseline for this view. The second uses run 3's
parent. Each side defaults to its original grades. No command changes the
parent or starts work. Read changes as candidate minus baseline. A single
trial is one observation. Brackets beside a repeated test show its trial range.
The last line spans the case means.

The CLI aligns case IDs regardless of display order. Missing required trials,
an unknown control, or differing inputs or grading policies leave both results
visible with an explanation and no changes. Older plans without frozen
comparison controls can still be inspected. Separate runs are historical.
Recorded scores exercise the calculations and say nothing about skill impact.

### Repeat a run or change its skill

```sh
mdbench plan --from 1 --rerun
mdbench plan --from 1 --new-version ./revised/SKILL.md
mdbench plan --from 1 --new-version - < revised.md
mdbench plan --from 1 --without-skill
```

Each command prepares a fresh review linked to run 1. Rerun uses the saved
bytes even when the file moved or the working draft changed. New version reads
the selected file, directory or pipe once. When the simple top-level `name`
in Markdown front matter changes, check the source and use
`--accept-name-change` to acknowledge it. Approval is still required to run.

The suite and settings stay fixed. Moving identical contents keeps the skill
version. A launch with a fresh request creates a new run. The result records
the application and schema versions, skill availability and observed use.
Recorded runs cannot verify use. A retired case carries a warning. A
quarantined case blocks replay while its prior score remains available.

### Launch a planned comparison

```sh
mdbench plan --skill v1/SKILL.md --also-skill v2/SKILL.md --compare-without-skill
mdbench plan --from 1 --compare-without-skill
```

Repeat `--also-skill` for distinct skill versions. Add `--compare-without-skill`
to include the unaided condition. The second example reruns the selected
saved skill and an unaided baseline. Both start with a local preview.

Approval covers every condition on one suite. Each gets a separate run.
A fresh random seed shuffles the order and the first position rotates across
cases. In JSON, `data.schedule` gives the group, seed, planned slots and trial
IDs in actual dispatch order. Retries keep their trial ID. The judge receives
only the authorized evidence and checks. Matching runs from separate launches
remain historical. A successful simulation demonstrates the workflow only.

## Create tests from a skill

On a new **Skill only** evaluation, choose a file, folder or pasted skill.
Select **Create tests** to choose your first default. If you choose
**Recorded tests**, the test list opens immediately. You can also reach
the model row with the arrow keys and Enter, or press **M**. Once you have
a default, **M** changes just the next draft. If an account check fails,
that choice stays in place for a retry in the same setup.
Press **S** on Main or in setup to change the saved default. These
choices apply to both drafting and answering in the same private history.
You can override each stage independently. Changing the default leaves
previous drafts, active work, comparisons and scores intact. Use **P** to
select an existing pack directly.

| Model | Who proposes cases | Writer | Independent review |
| --- | --- | --- | --- |
| Astra + Neon XHigh | Both, in alternating sessions | Astra | Neon XHigh |
| Astra | Astra | Astra | Fresh Astra session |
| Neon XHigh | Neon | Neon | Fresh Neon session |
| Apple on device | Apple | Apple | Fresh local session |
| Recorded tests | Existing library | No generation | Existing controls |

Astra and Neon use [your existing CLI sign-ins](authoring-connection.md).
Press **C** inside the picker to check Codex sign-in and whether Antigravity
lists Neon. Press **Esc** to stop a slow check. Credentials stay with the
clients. You can save a preference before signing in. Both clients must
pass their checks to use the combined mode.
The [Apple build](build.md#on-device-skill-review) works locally. A terminal
build with no model support configured keeps the recorded first-run shortcut.

Choosing a model never sends a skill. For external models, **Create tests**
first checks for the required CLIs. Review the recipients and request limit
before approving. Scroll to the end, then use Tab or Down and Enter to
approve included usage only. **Cancel** is selected by default. Esc cancels.
In combined mode both providers can receive the skill and prior titles.
Neon also receives the draft and private rubric to check it.

Three separate sessions are instructed to use no tools and read the
same captured Markdown. They consider core work, boundaries and regressions.
Each can suggest five decisions. The app checks the quoted text against the
skill, preserving word boundaries across wrapped lines. The reviewer sees
the spelling in the source. If there is too little coverage,
up to two more sessions look for gaps using the existing titles.

Priority is **5 × impact + frequency + 2 × additional reviewers**. Impact
and frequency are each 1 to 5. A group's strongest individual assessment
sets the base, and a reviewer counts once per group. Ties use higher impact
and then title. Grouping uses words in the titles, cited phrases and failure
descriptions. A proposal linking two groups joins them before scoring, so
review order does not decide which duplicates survive. Paraphrases can
still slip through. Inspect the reasoning with
**I** and open a test with **Enter**. Priority is independent of any
performance score.

Fresh sessions turn the highest priorities into private drafts. Each has a
setup, assignment, two proposed correct outputs, two contrasting mistakes
and three proposed literal checks. **Unverified** means a person still needs to check whether
the inputs support the answer. A note flags numerical values used in a required check
or proposed correct output that do not appear in the task or setup. They might be
derived values or invented facts. These drafts stay unverified. [Prepare a reviewed copy](#score-skill-tests-locally) to score text answers. The original suggestions and past scores never change.

Each completed draft is saved first. A fresh session receives only that
test and the cited rule. It checks whether the assignment is solvable and
whether the expected answer and checks agree. Inspect its reasoning with
**Enter**. A missing review stays visible. A review cannot certify a test.
Ten drafts require at most 25 generation requests including these reviews.
Before external generation, mdBench also checks each selected CLI once.

The app saves each review and draft in private history. Esc stops after
saving completed work. Reopen **Skill tests** on Main. An incomplete set
keeps its gaps visible.

### Scripts

List installations or save a default with `settings`. Use `settings --check`
to ask the clients about account or model availability. Use `--model` to
override it once. The preview does not send prompts. Review the returned
model, input and scope before reissuing the command with `--approve` and the
full `ids.approval`. Missing clients, an unavailable Apple build and restricted
CI sessions get a preview and warning without an approval ID. Changes to the
skill, prior ID, completed proposals, count, instructions or model invalidate
approval. Approve only when extra billing is disabled
and your plan covers the work. This operation cannot authorize a scored run.
With no saved preference, the CLI previews the combined model choice.

```sh
mdbench settings
mdbench settings --check
mdbench settings --model both
mdbench discover --skill SKILL.md --model neon --json
mdbench discover --skill SKILL.md --model neon --approve "$APPROVAL" --json
```

The explicit `--on-device` shortcut selects and approves Apple only. It
cannot be combined with `--model` or `--approve`. The default is ten
tests and the supported range is 1 to 12. The script accepts a file, directory
or piped Markdown with `--skill -`. Use a private destination for JSON.

```sh
mdbench discover --skill SKILL.md --tests 10
mdbench discover --skill SKILL.md --tests 10 --on-device --json
mdbench discover list
mdbench discover show "$ID" --json
mdbench discover --skill SKILL.md --after "$ID" --on-device --json
```

Use `ids.discovery` as `ID`. The preview rejects a missing draft or a changed
skill before any account checks. A follow-up reads the same skill and takes
only the titles of previously drafted tests into account. Pending and failed
proposals remain eligible. A follow-up creates a separate draft and keeps the
original intact. A changed skill needs a fresh discovery. Use **V** on an
existing result to compare versions under a frozen benchmark instead.

The JSON contains the skill fingerprint, model, instruction fingerprint,
reviewer proposals, ranked groups and selected tests. Each test carries its
source quote, line, priority and reviewer names. The draft records each
stage's model. Only the on-device path keeps all model calls local.
A generation request has a 120-second deadline on device and 180 seconds
with Codex or Antigravity.
A model refusal or context overflow can interrupt generation. There is no
silent truncation or fallback. A rejected draft is marked and the rejected
text is discarded. Creating a short set returns exit 3. Inspecting an existing
draft with `discover show` returns exit 0 even if `data.partial` is true.
An interrupted set can contain just the saved reviewer notes. Restricted
CI cannot dispatch.

Edit [review instructions](../policies/skill-review.md),
[external drafting instructions](../policies/test-drafting.md),
[Apple drafting instructions](../policies/local-drafting.md),
[external review instructions](../policies/test-review.md),
[Apple review instructions](../policies/local-review.md) or
[follow-up instructions](../policies/next-review.md) and rebuild to revise
the prompts. These files are separate from the skill being measured.

## Create tests from the recorded library

The offline author selects ten distinct code tests by default. Use `--tests` for 1–13. Generation, validation and evaluation each have their own plan and grant. Run a stage only after reviewing its plan and applying its matching policy from a trusted operator directory. Each request key names a single attempt.

```sh
mdbench plan --skill ./SKILL.md --generate --json
mdbench review "$P1" --json
mdbench run "$P1" --approve "$P1" --grant "$G1" --request draft-1 --json
mdbench draft show "$DRAFT" --json

mdbench plan --validate "$DRAFT" --json
mdbench review "$P2" --json
mdbench run "$P2" --approve "$P2" --grant "$G2" --request checks-1 --json

mdbench plan --draft "$DRAFT" --compare-without-skill --json
mdbench review "$P3" --json
mdbench run "$P3" --approve "$P3" --grant "$G3" --request pair-1 --json
```

Set `P1`, `P2` and `P3` from each response’s `ids.plan`, and `DRAFT` from the first run’s `ids.draft`. Only the third run starts trials. These are simulations. The candidate skill is saved for evaluation and withheld from the local validation controls. The optional validation settings file accepts `{"policy":"controls-v1","recipient":"local","ceiling":0}`.

Use the same review and launch sequence with each new plan.

```sh
mdbench plan --extend "$DRAFT" --tests 13
mdbench plan --repair "$DRAFT" --case 2
mdbench plan --propose-checks "$DRAFT" --case 2
mdbench draft show "$DRAFT" --json
mdbench draft accept-checks "$DRAFT" --at-revision "$REV" --case 2
mdbench plan --validate "$DRAFT"
```

Extension takes a new total. Repair restores that slot’s recorded assignment. Use `decline-checks` in place of `accept-checks` to keep the original. Validation skips unchanged ready tests. An edit without matching recorded evidence stays in the draft. Review a fresh evaluation plan after editing. A completed run retains its frozen selection for replay.

Find saved draft IDs with `mdbench draft list`. After interruption inspect `mdbench request show KEY`. If the original coordinator is gone and slots remain claimed, preview `mdbench plan --reconcile-draft "$DRAFT"`. Approve the local receipt check with `mdbench run "$CHECK" --approve "$CHECK" --request inspect-1`. It cannot issue work. Then `mdbench plan --continue-draft "$DRAFT"` proposes only missing slots or pending checks.

In the terminal, select the CLI maintenance pack, open its list and press
**G** for recorded authoring. Use **E** to edit a test and **P** to propose
or review checks. **V** validates pending tests. **R** opens the evaluation
review once all rows are ready.

**Ctrl+C** during a stage saves progress. When a draft is your only saved
work, reopening mdBench without a skill path selects it on Main. Press
**Enter** to open it, then **K** to continue or **Z** to check an interrupted
worker. **?** shows the remaining actions.

## Export a saved result

```sh
mdbench export 1 > result.json
mdbench export 1 --grade-set original --format markdown > result.md
```

Choose a grade set ID to export a regrade. The JSON file uses `mdbench_report` schema 1.
With the global `--json` flag this document is under `data` inside the command response.
The Markdown view is for reading. Both show simulated status, selection, test and trial
coverage, evidence omissions and available controls. Scores are exact fractions.
Individual retries belong to the same planned trial. Private answers, grading excerpts
and executable inputs stay local. A public file cannot authorize execution or regrading.

## Inspect a public file offline

```sh
mdbench import result.json
mdbench list
mdbench show 2 --case 1 --trial 1
mdbench compare 2 --against 1
mdbench export 2 > copy.json
```

Use the history numbers printed on your machine. Import accepts the raw export from a
literal file under the input root. It recognizes `mdbench_report` schema 1, checks the
size, duplicate keys, sensitive data, stable IDs, membership, trial counts and totals
before saving. References are inert. Each import gets a fresh local ID while the
source run ID stays in the document. Imported files cannot start jobs, supply a
baseline for execution, or regrade answers.

`show --json` keeps supplied totals under `data.report.document.reported` and the
local calculation under `data.report.recomputed`. Read `data.report.reasons` for
gaps. Decimal precision is keyed by metric in `rounding` and uses nearest with ties
away from zero. Unspecified totals are compared exactly. Comparisons depend on the
disclosed controls. A matching fingerprint checks internal consistency and does
not authenticate the author. A subset remains a subset even when all its trials ran.

Open an imported entry from Main to inspect its test rows and reported totals.
Enter opens a test or metric. I shows omissions, source, filters and reasons a
comparison is unavailable. C lists historical baselines. Enter on a disabled
baseline explains which controls or measurements are missing.

## Review a calibration pilot

```sh
mdbench plan --from 1 --pilot --target score-8
mdbench review PLAN_ID
mdbench grant template PLAN_ID --json
# Apply the separate pilot grant using the operator procedure above.
mdbench run PLAN_ID --approve PLAN_ID --grant PILOT_GRANT_ID --request pilot-01
mdbench pilot show 1
```

The initial target is at least 8 of 10. A declared binary benchmark would require
`success-1`. The local recording profile supports the ten-point target only. A pilot
pairs five trials with the skill and five without it for each test. A ten-test pilot
therefore schedules 100 trials before retries. View requested seeds and actual
dispatch order in the run receipt. The recordings are deterministic, so the seeds
are allocation records only. Counts stay inconclusive and never promote a case.

Findings follow the frozen suite, skill, environment, model, grading and pilot policy.
An updated skill starts unmeasured. Use the original history number to view older
counts. With ten valid independent observations, the [Wilson interval](https://www.itl.nist.gov/div898/handbook/prc/section2/prc241.htm)
estimates the hit probability for one condition on one case. It cannot quantify the
effect of the skill across tests. A human reviews any proposed regression case and
its new revision requires a fresh baseline.

From a saved results list, press P to see calibration history and preview a pilot.
Cancel is selected initially. Scroll through the workload and approval, then use
Tab and Enter to authorize it. The pilot opens on its findings after completion.
P on a saved pilot reopens the counts. Inside a test, P still opens the prior answer.

## BenchFlow results

```sh
mdbench import selected.jsonl --format benchflow-selected-v1.1
mdbench import result.json --format benchflow-c40f5ef8
```

The first profile reads one agent group and run from the SkillsBench v1.1
selected-trial dataset. The second reads one raw trial under the pinned
[BenchFlow result schema](../tests/fixtures/reports/benchflow/README.md).
The profile names identify which shape to validate. The raw file lacks a
self-reported version. Neither file establishes the task revision or a full
benchmark total. Unknown numeric rewards retain their names and values without
a preference. Results stay read-only. A text response cannot substitute for
the offer-letter task's required DOCX file.

## Harbor results

Use `mdbench import DIRECTORY --format harbor-v1` with a single evaluation
group. Include the job's `result.json` and one `result.json` per direct
trial directory. The reader accepts [v1 results and the documented unversioned
form](../tests/fixtures/reports/harbor/README.md) up to 1 MiB combined. It
never follows a URI or reads logs. A supplied subset shows its own coverage
alongside the original totals. Retries belong to the job. They do not increase
the number of trials. Missing IDs, missing controls and unknown metric rules
prevent comparison. The report cannot launch a run.

### Score skill tests locally

On Main, open **Skill tests** and press **E** on a completed draft. Tab and
Shift+Tab move between fields. Review the setup, task, checks and four example
outputs. Older drafts may have two blank fields. Correct any errors the
independent review identified. When it requests a change, you must edit the
proposal before approving it. Press **F5** to validate, read the summary and
save a reviewed copy. The original stays available with `discover show`.

Apple exercises use three source records and two decisions. The two correct
reports differ in row order. Each bad report changes one decision. The
local reviewer sees the source records and proposed result without the
deliberate mistakes. The app tests the checks against all four outputs.
Verify the calculations and units yourself before approving them.
If the local writer fails, it can retry once within the original request
limit. A refusal never triggers a retry. A failed optional gap review leaves
the three successful initial reviews available for drafting.

Use `+text` to require a literal substring or `-text` to forbid one. At least
one check must require text. Both good answers must satisfy all three.
Both mistakes must fail, for different combinations of checks. Every check
must catch at least one mistake. Use this method only when those exact
strings matter. A matching string cannot prove a program works or a piece of
writing is accurate. No supplied code runs.

Once a test is ready, **M** selects the answer model for one run. **R**
previews all ready tests. Paste the original skill if prompted. Check the
recipients and request limit before approving. A draft approval cannot
start a run. **A** scores a pasted answer for the selected case without
a model. **Esc** stops remaining work. **S** opens the last score.

| Selection | Who answers one ready test | How mdBench scores it |
| --- | --- | --- |
| `astra` | Codex runs Astra | Three local checks |
| `neon` | Antigravity runs Neon XHigh | Three local checks |
| `both` | Both clients answer separately | Same checks, separate averages |
| `apple` | Apple on device, when available | Three local checks |

Without an override, mdBench uses the saved default. With no saved default,
it uses the draft's original model selection if recognized. A **Recorded
tests** default requires you to select a model or supply answers. A missing
client or failed account check cannot switch the selection.

Each answer session receives only the skill, setup and assignment. mdBench
keeps the reviewed controls out of these requests. Check [what is shared
during drafting](authoring-connection.md#what-gets-shared) separately.
For ten ready tests, `both` allows up to twenty answer requests after
two account checks. The approval is specific to this run configuration.

All three checks have equal weight. Zero counts. Missing answers are
unscored. An external failure stops further requests and saves incomplete
coverage. The result lists each model's answers, checks, average percentage
and coverage. In JSON, `data.by_model` is keyed by the requested model ID.
For two models, `data.average_percent` is null and `data.scored` counts
scored answers across the two models. These private text scores remain
separate from ten-point pack runs and public benchmark reports.

For the CLI, use a private working directory within the input root. Save the
editable template, revise it, then inspect the validation summary.

```sh
umask 077
mdbench discover edit "$ID" --case 1 > checks.json
mdbench discover edit "$ID" --case 1 --file checks.json
mdbench discover edit "$ID" --case 1 --file checks.json --approve "$EDIT_APPROVAL"
```

For a task requiring the labels A and B in order, an example sheet is

```json
{
  "setup": "A and B tied. They arrived in that order. C withdrew.",
  "task": "List active labels in arrival order separated by a space. A prefix is optional.",
  "checks": ["+A B", "+B", "-C"],
  "accepted": ["A B", "Active labels A B"],
  "rejected": ["B A", "A C"]
}
```

Preview a run with the original skill or with a JSON file of supplied answers
such as `{"1":"B A"}`. Repeat the same command with the approval from that
preview. Omit `--case 1` to include every ready case. In that mode the answer
file must contain exactly their numbered keys.

```sh
mdbench discover run "$ID" --case 1 --answers answers.json
mdbench discover run "$ID" --case 1 --answers answers.json --approve "$RUN_APPROVAL"
mdbench settings --model both
mdbench discover run "$ID" --skill SKILL.md
mdbench discover run "$ID" --skill SKILL.md --approve "$PAIR_APPROVAL"
mdbench discover run "$ID" --skill SKILL.md --model neon
mdbench discover run "$ID" --skill SKILL.md --model neon --approve "$NEON_APPROVAL"
mdbench discover scores "$ID"
mdbench discover result "$SCORE_ID"
```

Use the `ids.approval` from each matching preview. A changed input or
model requires another preview. Each approved run creates a new
score ID with a frozen copy of the reviewed checks. To repeat the synthetic
provider and terminal test, run `python3 -B tests/model_selection.py target/debug/mdbench`
on the combined build. Add `--apple-evaluation` only for an authorized local
Apple model test with synthetic inputs.
