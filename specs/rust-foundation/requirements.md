# mdBench Rust foundation

**Draft for requirements review · 25 December 2026**

**Does this instruction file help the same agent do better work?** An author should be able to see which tasks improved, inspect a regression and decide whether to keep a change. A stronger model or a harder benchmark should never erase the evidence behind an earlier decision.

Start with one skill and **10 distinct tests**. Adjust the count, review the work and run it. Open a score to see the answer and how it was graded. For a replayable run, try a revised skill or measure the same agent without it on exactly the same work.

A **pack** is a versioned collection of tasks. A **suite** is the exact selection used in an evaluation. A **run** evaluates one condition, such as using a particular skill version or no skill. A **trial** is one planned repetition of a test in that run. A retry is another attempt to finish that same trial.

## 1. Start an evaluation

As a skill author, I want to try a file immediately and adjust the breadth of the evaluation in place.

- **1.1** WHEN I open the terminal UI, THE SYSTEM SHALL offer one new evaluation action and saved runs newest first. A supplied file or skill directory takes me directly to setup.
- **1.2** WHEN I choose a source, THE SYSTEM SHALL accept a Markdown file, a directory containing SKILL.md or multiline pasted text. The editable path starts at the previous file or `~/.agents/skills/`, supports completion and can be replaced entirely. Treat paths as data, never shell commands.
- **1.3** WHEN a requested skill is empty, unreadable or outside permitted access, THE SYSTEM SHALL preserve the draft, source and saved versions. Offer a correction or paste in the terminal UI. Never interpret invalid input as a request to run without a skill.
- **1.4** WHEN I start a fresh evaluation without overrides, THE SYSTEM SHALL select Auto and request **10 distinct tests**, with one trial per test. Offer −, + and direct entry during setup and draft review. Keep the count independent of trials per test and worker capacity. Accept the same count through the CLI.
- **1.5** WHEN I request a positive integer within the source and resource limits, THE SYSTEM SHALL honor it, including counts above 12. For an invalid count or insufficient distinct tasks, show the limit and an actionable choice before spending. Never silently change the count, duplicate tasks or substitute another source.
- **1.6** WHEN I add, remove or replace tests in a draft, THE SYSTEM SHALL retain unaffected cases and edits, show the new count and allow a custom assignment with setup and optional expectations. Changing a frozen selection creates a new revision.
- **1.7** WHEN I select a skill, THE SYSTEM SHALL identify the exact Markdown and any included files for review. Use only those reviewed contents. If the source changes, keep the reviewed copy or require approval of the new one before using it.
- **1.8** WHEN I configure an evaluation or open a replayable run, THE SYSTEM SHALL offer an inline choice to run without a skill or plan a comparison on one frozen suite. Default to the selected skill alone for new evaluations. Show the conditions and trial count before starting. Never start extra runs just to display a comparison.

## 2. Choose the work independently of the skill

As an evaluator, I want to use generated work, my own examples and established benchmarks with the same review and comparison flow.

- **2.1** WHEN Auto is selected, THE SYSTEM SHALL propose a relevant, compatible local benchmark or offer generation if none fits. Show the source, revision or generation policy and selection size before use. An explicit choice takes precedence.
- **2.2** WHEN I choose a built-in, local, community or external pack, THE SYSTEM SHALL load tasks without generation and preserve upstream IDs and rules. Label the full release, a subset or a modified variant accurately. Edits to upstream tasks or grading rules create a separate variant with a link to its source.
- **2.3** WHEN I review a suite, THE SYSTEM SHALL show numbered cases, their distinct goals, required inputs and expected deliverables. For generated suites, cover different decisions the skill should improve. Flag cases that merely rename inputs. Never alter an imported benchmark to increase variety.
- **2.4** WHEN I approve a suite, THE SYSTEM SHALL freeze the source revision, ordered case IDs, assignments, starting files, environment requirements, criteria, checks and scoring rules. Record how the cases were selected, including skill-informed generation or prior calibration. Changing skills leaves the suite and its identity intact.
- **2.5** WHEN I add, update or remove one pack, THE SYSTEM SHALL preserve other packs and historical results. Resolve and verify assets against the selected revision without a compiled list of fixtures. Missing or changed assets block only affected operations. Never silently use a newer revision.
- **2.6** WHEN a case is retired or quarantined, THE SYSTEM SHALL exclude it from new Auto selections and show the reason and any replacement on affected records. Preserve historical scores. Warn before an explicit rerun of a retired case and block execution of quarantined cases.

## 3. Generate difficult, fair tests

As an author, I want the test to expose a plausible mistake that a competent model could make.

- **3.1** WHEN mdBench drafts, extends or repairs a generated suite, THE SYSTEM SHALL apply the selected version of the authoring instructions consistently and record its version, generator and settings. Separate public assignments from private references, withheld inputs and grading evidence.
- **3.2** WHEN the initial policy is used, THE SYSTEM SHALL require a realistic starting state, a concrete deliverable, at least three relevant sources and at least three interacting rules. Include a conflict with a discoverable resolution, a boundary and existing behavior that must survive. Reject tasks solvable by repeating the example.
- **3.3** WHEN drafting code work under this policy, THE SYSTEM SHALL supply a reproducible starter defect, expected behavior and at least nine distinct behavioral examples covering the defect, controls, boundaries, regressions and an unseen variation. Verify that the unchanged starter misses the target.
- **3.4** WHEN drafting writing work under this policy, THE SYSTEM SHALL supply a reader, channel, conflicting records and a rule for resolving them. Check the deliverable against source facts, quantities, omissions and related decisions. Accept equivalent language.
- **3.5** WHEN validating a generated test under the initial policy, THE SYSTEM SHALL require the worked reference and a materially different valid solution to satisfy all required checks. For a unique output, accept two valid derivations. Two plausible mistakes must fail for different reasons. Reject ambiguity and shortcuts that reach the target.
- **3.6** WHEN a draft is ready, THE SYSTEM SHALL require author review before freezing and allow changes during review. Revalidate affected cases after edits. Generating or inspecting a draft shall never launch an evaluation or calibration pilot.
- **3.7** WHEN validating an authored case, THE SYSTEM SHALL apply the selected policy’s versioned checks and expected outcomes. Record how evidence resolves each check and any conflicts. Allow exact or binary outcomes. Keep unverified cases and cases with unexpected validation results in draft and explain why.
- **3.8** WHEN I add a custom test without an expected answer, THE SYSTEM SHALL let me supply checks or request suggested checks for review. Keep the test in the draft until its checks are approved and validated. Never silently drop it, count it as zero or freeze it without a scoring rule.

## 4. Use interchangeable tools

As a maintainer, I want to change the benchmark, agent or grading method without rebuilding the rest of the product.

- **4.1** WHEN the terminal UI or headless CLI submits the same inputs and settings, THE SYSTEM SHALL apply the same Rust evaluation rules, permission checks, run format and score calculations. OpenTUI is the intended terminal presentation. Core evaluation must work without a display.
- **4.2** WHEN configuring authoring, validation or a run, THE SYSTEM SHALL allow independent selection of compatible sources, generation policies, agents, models, skill delivery methods, environments, verifiers, judges and aggregation rules. Show and record the effective choices for each stage.
- **4.3** WHEN a pack can be graded entirely by deterministic checks, THE SYSTEM SHALL run it without a model judge. Support rubric-based and mixed grading where required. Estimate work from the selected stages, retry policy and trial counts. Enforce user spending limits independently.
- **4.4** WHEN I import a report, THE SYSTEM SHALL validate it offline without executing code or fetching references. Retain provenance, selection filters, selected and total counts, named metrics and distinct failure reasons when supplied. Mark missing information as unknown. Never present a subset as a full benchmark.
- **4.5** WHEN a second pack, runner, grader or storage option is introduced, THE SYSTEM SHALL preserve the existing review, history and comparison flow for supported operations. A data-only pack shall require no UI changes or executable extension.
- **4.6** WHEN running headlessly, THE SYSTEM SHALL support review, execution, reruns, new versions, no-skill runs, comparisons and evidence inspection without prompts or a UI. In JSON mode, send only versioned JSON to stdout and diagnostics to stderr. Document exit statuses for complete, partial, cancelled and failed operations.
- **4.7** WHEN preparing a stage, THE SYSTEM SHALL check that the selected tools can deliver the reviewed skill and files, run the required checks in isolation and produce the evidence the grader needs. Block incompatible work before dispatch and name the missing capability. Never silently drop files, checks or required outputs.
- **4.8** WHEN preparing a headless run, THE SYSTEM SHALL show the inputs, suite, settings and requested permissions for review and provide an identifier for that exact plan. Accept explicit approval tied to the identifier. If required inputs, review or spending and access permissions are missing or stale, exit nonzero with a remedy before the affected action.

## 5. Run independent trials safely

As an operator, I want every permitted worker busy without one task influencing another or gaining access to my machine.

- **5.1** WHEN any stage would share data, incur charges, execute checks or expand access, THE SYSTEM SHALL verify approval covers the exact inputs, recipient, actions, limits and capabilities. Show changes before use. Stop if permissions or isolation cannot be enforced.
- **5.2** WHEN starting a trial, THE SYSTEM SHALL use fresh context and an isolated workspace with only the approved inputs and assigned skill, if any. Exclude grader material, other trials, prior sessions and ambient skills. Deny access to personal files, credentials and the network by default. Treat packs, instructions and outputs as untrusted data.
- **5.3** WHEN work is ready, THE SYSTEM SHALL fill and refill slots within current provider, workspace, resource, budget and user limits. Bound execution and judging independently, honor rate limits and record actual concurrency separately from policy.
- **5.4** WHEN work progresses, THE SYSTEM SHALL keep progress and cancellation available during generation, execution and scoring. Show queued, running, scoring, completed and interrupted states in place. Let me read tests while workers run. Out-of-order results must never move focus or switch tabs.
- **5.5** WHEN work stops or times out, THE SYSTEM SHALL stop affected dispatch and owned processes, preserve completed evidence, mark unfinished work and ignore late updates. Treat uncertain external completion and charges as unresolved.
- **5.6** WHEN planning trials, THE SYSTEM SHALL fix the retry rules and retain every attempt against its original trial. Distinguish a wrong answer from execution and grading errors. Retry only eligible failures within budget. Never retry for a better answer or count a retry as an extra trial.
- **5.7** WHEN validating or grading untrusted work, THE SYSTEM SHALL isolate its execution from private answers, grading logic, unrelated evidence and score records. Expose only the input needed for the current check. Refuse checks that require breaking isolation.
- **5.8** WHEN admitting billable work, THE SYSTEM SHALL count confirmed charges and the maximum remaining cost of outstanding and unresolved requests across stages, workers and retries. Block dispatch when the approved ceiling cannot be guaranteed.
- **5.9** WHEN work runs, THE SYSTEM SHALL enforce declared per-attempt and aggregate time, memory, process, storage and output limits. Identify the exhausted limit. Reduce concurrency to preserve the agreed resources per trial. Stop if even one trial cannot fit.
- **5.10** WHEN reopening an interrupted run, THE SYSTEM SHALL show saved outputs and unfinished or uncertain attempts without automatically repeating work. Allow authorized continuation from saved evidence where supported. Count each trial once and retain the attempt history.

## 6. Understand every score

As an author, I want to see the answer, the expectation and the evidence behind each point.

- **6.1** WHEN I open a test, THE SYSTEM SHALL show the assignment and sources under Test and the permitted reference, reasoning and checks under Expected. Explain withheld references. Enable Result only after a valid score exists. For each unscored trial, show the status, failure reason or exhausted limit under Test and offer View output when an answer was saved.
- **6.2** WHEN a model judge is used, THE SYSTEM SHALL give a fresh judge only the relevant rubric and bounded evidence for that trial. Validate its response against the selected versioned schema. Require one valid rating per applicable criterion, a reason and evidence from that trial. Reject missing, extra, duplicate or unsupported ratings. Compute totals from validated ratings and verified checks. A judge cannot overwrite a deterministic finding or the captured answer.
- **6.3** WHEN the initial mdBench rubric applies, THE SYSTEM SHALL award two points for each of four required checks met. Only after all four are met can two disclosed improvements earn one point each. The reference and calibration target are 8/10. Show the answer, evidence and reasons for every point awarded or withheld.
- **6.4** WHEN displaying results under the initial mdBench rubric, THE SYSTEM SHALL average valid trials per test and then scored tests equally, with rounding only for display. Show every score, the average and coverage for both tests and trials. Count genuine zeros. Mark missing scores separately and show no average if none were scored. If grading fails, retain a way to read the answer.
- **6.5** WHEN an external benchmark defines its own metrics, THE SYSTEM SHALL preserve each metric’s units, denominator, aggregation, missing-data rules and whether higher or lower is better. Keep incompatible metrics separate. Never infer a preferred direction, impose a universal pass/fail label or convert native scores to the mdBench scale.
- **6.6** WHEN regrading is supported, THE SYSTEM SHALL link the new grade to the saved evidence, record the changed grader or rules and preserve the original grade. Refuse regrading if required evidence is missing or incompatible and identify the affected artifacts.

## 7. Repeat and compare fairly

As a returning user, I want to know whether the change I made helped, including which individual tests got worse.

- **7.1** WHEN a run begins, THE SYSTEM SHALL assign a unique ID and record the parent, time, schema and app versions, skill snapshot or absence, suite revision, effective settings and planned trials. Link evidence by run, case and trial ID. Reuse the skill version when only its path changes.
- **7.2** WHEN I choose Rerun, THE SYSTEM SHALL use the saved skill bytes, suite and settings. New version shall let me reread or replace the file or paste a revision, warn about a different declared skill and reuse the selected run's tests without a second picker. Both actions create a new run linked to the selected parent.
- **7.3** WHEN I choose a no-skill baseline or compare skill versions, THE SYSTEM SHALL reuse the same frozen suite and vary only the skill condition. Match case IDs, inputs, resolved agent and model versions, tools, environment, trial and retry rules, budgets, verifier and judge versions, scoring rules and metrics. Record skill availability separately from observed use. Show unknown when use cannot be verified.
- **7.4** WHEN all required outcomes are present and settings match, THE SYSTEM SHALL show signed changes from the named baseline per test and overall where defined. Identify improvements and regressions only for metrics with a known direction. For incomplete or unverifiable comparisons, show the results and reason without a delta. The initial rubric requires a valid score for every planned trial.
- **7.5** WHEN I reopen history, THE SYSTEM SHALL read local records without model calls or installed packs. Preserve earlier records through pack changes, invalid imports and interrupted writes. Identify a damaged or unsupported record without hiding valid runs.
- **7.6** WHEN displaying, saving or exporting evidence, THE SYSTEM SHALL redact sensitive values, exclude credentials and mark omissions and truncation. Reject unsafe inputs before retaining a replayable snapshot. Provide versioned JSON results and Markdown reports with provenance and limitations.
- **7.7** WHEN I plan a comparison, THE SYSTEM SHALL balance or randomize condition order, withhold condition labels from graders and record any unavailable controls. Label comparisons of separately collected results as historical.
- **7.8** WHEN reporting differences, THE SYSTEM SHALL show distinct case counts separately from valid repetitions. Label single-trial changes as observations. For repeated trials, distinguish variation within a test from differences across tests and explain any uncertainty estimate.
- **7.9** WHEN importing or exporting results, THE SYSTEM SHALL identify unsupported, restricted or omitted fields and explain which comparisons, reruns or regrades are unavailable. Honor redistribution limits and keep private grading material out of public reports. Reimporting mdBench JSON must preserve disclosed metrics, units, coverage, failure reasons, provenance and limitations.
- **7.10** WHEN viewing a run, THE SYSTEM SHALL let me choose any compatible saved run as the baseline in place. For a new version, default to its parent if compatible. Identify both runs and explain incompatibilities. Changing the baseline leaves parent links and results intact and launches no new work.

## 8. Keep benchmarks useful as models improve

As a benchmark maintainer, I want harder work for newer models and stable comparisons for existing users.

- **8.1** WHEN I select regression, challenge or external work, THE SYSTEM SHALL distinguish frozen regression cases, evolving challenge revisions and upstream releases. Record the exact selection before the first trial. For new revisions, identify added, changed, replaced and removed cases when a predecessor is available. Require a fresh baseline for comparison.
- **8.2** WHEN showing difficulty, THE SYSTEM SHALL use only calibration matching the case revision, resolved model, environment, skill snapshot or absence, grading rules and independently versioned calibration policy. Mark other combinations unmeasured. Keep prior results visible under their original conditions.
- **8.3** WHEN I explicitly authorize the initial calibration pilot, THE SYSTEM SHALL support five independent trials per test without the skill and five with it, randomize their order and conceal the condition from graders. Hold all other material settings constant and show outcomes and uncertainty.
- **8.4** WHEN all ten pilot trials for a case are valid, THE SYSTEM SHALL flag a possible ceiling if at least four of five unaided trials reach the frozen target. If neither condition ever reaches it, flag solvability and grading for review. Incomplete pilots remain inconclusive. Apply changes only to future revisions.

## 9. Keep the terminal quiet

As a keyboard user, I want the next action to be obvious and the evidence easy to reach.

- **9.1** WHEN reviewing tests, THE SYSTEM SHALL keep one numbered list through execution and results. Align scores and show the average and coverage as results arrive. Keep controls brief and logs in the reader. Returning restores the row and scroll position. Offer Rerun, New version and Main on completion when applicable.
- **9.2** WHEN using the terminal UI at 40 columns by 16 rows or larger, THE SYSTEM SHALL keep focus, warnings, scores and primary actions legible without color or icons. Make all actions keyboard accessible. Preserve selection and pending text across resizes. Below that size, explain how to restore the view.
- **9.3** WHEN editing pasted instructions, THE SYSTEM SHALL start in ordinary text mode, expose a keyboard toggle for optional Vim controls and preserve text and cursor across mode changes. Typing must never trigger run shortcuts. Backing out to the picker keeps the draft available without applying it.
- **9.4** WHEN displaying untrusted text in the terminal or CLI, THE SYSTEM SHALL render control sequences inert, distinguish supplied content from trusted controls and prevent it from concealing warnings, changing focus or triggering actions.

## Acceptance examples

| Situation | Observable outcome |
| --- | --- |
| Start at 10, reduce to 8, then request 13 on a capable source | 13 distinct cases. The retained eight keep their content. Two workers still run at most two trials concurrently. |
| A fixed pack has eight eligible tasks and the request is ten | Explain the limit and offer eight or a different source. No duplicates, silent fallback or spending. |
| A task requires a repository patch but the runner returns text only | Identify the missing patch before launching the runner. No model calls for this stage. |
| A headless run lacks approval for a new data recipient | Return an actionable nonzero status without prompting or sending the input. |
| I approve a CLI preview and then change one check | The previous approval no longer applies. Show what needs review and stop before dispatch. |
| I add a custom test without an expected answer | Keep my setup and the other cases. Offer to draft checks. The suite can freeze once I review the checks and they validate. |
| A result arrives while I am reading the next test’s expected answer | Update the score in the list. Keep the selected test, tab and scroll position. |
| Four required checks pass without bonuses, then one breaks on a hidden example | The first answer earns 8. The second earns 6 if the other three hold, even if both improvements are present. |
| Run the calibration pilot on ten cases | 100 planned trials across two conditions and ten distinct cases. Retries do not increase those counts. |
| Score three tests with 0, 8 and a grading error | Average 4.0 across 2 of 3. The third answer remains readable. |
| One of five trials earns 10 and the other four time out under the initial rubric | Show 10 with 1 of 5 scored. Withhold the comparison against five complete baseline trials. |
| Eight workers are ready, two units of budget remain and one is reserved for an unresolved request | At most one new request costing up to one unit can start. |
| Restart after saving an answer but before grading it | Result stays disabled for a test with no scores. View output opens the saved answer and shows the interruption without another call. |
| Edit a file after run 41, then select run 41 again | Rerun uses the old bytes. New version uses the reviewed edit. Both point to run 41. |
| I create version 2 in run 43 from run 41, then compare it with no-skill run 42 | The comparison shows run 43 against run 42. Run 41 remains the parent. No new trials start. |
| Reorder an imported report or change its verifier | Reordering preserves matches by ID. Changing the verifier prevents a direct score delta. |
| A benchmark reports error rate falling from 12% to 9% | Show a change of −3 percentage points. Mark it as an improvement if lower is better. |
| A saved report covers 12 of 86 tasks and lists a timeout and a verifier error | Reopening the exported JSON shows 12 of 86, both failure reasons and any omitted evidence. The report alone cannot supply a missing runnable pack. |
| A case is quarantined after its reference answer leaks | Auto skips it. The previous score remains readable with a warning. A replacement gets a fresh baseline. |

## Scope and open questions

The first end-to-end evaluation should prove the full path from reviewed skill to saved, comparable results. Validate it with one built-in pack and one independent source. Prioritize saved reports from Harbor and SkillsBench via BenchFlow before managed external execution. Record any missing provenance and respect upstream distribution terms.

**Non-goals for the foundation** include a hosted service, public pack marketplace, automatic scanning of personal directories, arbitrary executable plugins, a web dashboard and migration of prototype storage. This phase selects no dependencies and authorizes no external execution.

**Open questions for review**

1. Which agent and isolated environment should be supported first for live runs? Codex is the initial candidate.
2. Which real pack and pinned revision should supply the first external comparison? A small, skill-relevant SkillsBench subset is the initial candidate.
