# mdBench Rust foundation

**Draft for requirements review · 25 December 2026**

**Does this instruction file help the same agent do better work?** An author should be able to see which tasks improved, inspect a regression and decide whether to keep a change. A stronger model or a harder benchmark should never erase the evidence behind an earlier decision.

Start with one skill and **10 distinct tests**. Adjust the count, review the work, run it and open the evidence. From any saved run, repeat it, try another version or compare against the same agent without the skill.

A **pack** is a versioned collection of tasks. A **suite** is the exact selection used in an evaluation. A **trial** is one attempt at one test under one condition, such as running without the skill. A **run** records one condition, its trials and their outcomes.

## 1. Start an evaluation

As a skill author, I want to try a file immediately and adjust the breadth of the evaluation in place.

- **1.1** WHEN I open mdBench, THE SYSTEM SHALL offer one new evaluation action and saved runs newest first. A supplied file or skill directory shall take me directly to setup.
- **1.2** WHEN I choose a source, THE SYSTEM SHALL accept a Markdown file, a directory containing SKILL.md or multiline pasted text. The editable path starts at the previous file or `~/.agents/skills/`, supports completion and can be replaced entirely. Treat paths as data, never shell commands.
- **1.3** WHEN input is empty, unreadable or outside permitted access, THE SYSTEM SHALL preserve my draft and offer a correction or paste without changing the source or a saved version.
- **1.4** WHEN I start a fresh evaluation without overrides, THE SYSTEM SHALL select Auto and request **10 distinct tests**, with one trial per test. Offer −, + and direct entry during setup and draft review. Keep the count independent of trials per test and worker capacity. Accept the same count through the CLI.
- **1.5** WHEN I request a positive integer within the source and resource limits, THE SYSTEM SHALL honor it, including counts above 12. For an invalid count or insufficient distinct tasks, show the limit and an actionable choice before spending. Never silently change the count, duplicate tasks or substitute another source.
- **1.6** WHEN I add, remove or replace tests in a draft, THE SYSTEM SHALL retain unaffected cases and edits, show the new count and allow a custom assignment with setup and optional expectations. Changing a frozen selection creates a new revision.

## 2. Choose the work independently of the skill

As an evaluator, I want to use generated work, my own examples and established benchmarks with the same review and comparison flow.

- **2.1** WHEN Auto is selected, THE SYSTEM SHALL propose a relevant, compatible local benchmark or offer generation if none fits. Show the source, revision or generation policy and selection size before use. An explicit choice takes precedence.
- **2.2** WHEN I choose a built-in, local, community or external pack, THE SYSTEM SHALL load its tasks without requiring generation, preserve upstream identifiers and rules, and distinguish a full benchmark from a sample or modified variant.
- **2.3** WHEN I review a suite, THE SYSTEM SHALL show numbered cases, their distinct goals, required inputs and expected deliverables. For generated suites, cover different decisions the skill should improve. Flag cases that merely rename inputs. Never alter an imported benchmark to increase variety.
- **2.4** WHEN I approve a suite, THE SYSTEM SHALL freeze its source and revision, ordered case IDs, assignments, initial files, environment requirements, criteria, checks and scoring rules. Keep the skill ID independent of the benchmark ID. Replacing the skill must leave the frozen suite unchanged.
- **2.5** WHEN I add, update or remove one pack, THE SYSTEM SHALL preserve other packs and historical results. Resolve files and environment requirements from the selected revision and verify their integrity without a compiled list of fixtures. If a required asset or version is missing, identify it and block only the affected operation. Never silently run a newer revision.

## 3. Generate difficult, fair tests

As an author, I want the test to expose a plausible mistake that a competent model could make.

- **3.1** WHEN mdBench drafts, extends or repairs a generated suite, THE SYSTEM SHALL apply the selected version of the authoring instructions consistently and record its version, generator and settings. Separate public assignments from private references, withheld inputs and grading evidence.
- **3.2** WHEN the initial policy is used, THE SYSTEM SHALL require a realistic starting state, a concrete deliverable, at least three relevant sources and at least three interacting rules. Include a conflict with a discoverable resolution, a boundary and existing behavior that must survive. Reject tasks solvable by repeating the example.
- **3.3** WHEN drafting code work under this policy, THE SYSTEM SHALL supply a reproducible starter defect, expected behavior and at least nine distinct behavioral examples covering the defect, controls, boundaries, regressions and an unseen variation. Verify that the unchanged starter misses the target.
- **3.4** WHEN drafting writing work under this policy, THE SYSTEM SHALL supply a reader, channel, conflicting records and a rule for resolving them. Check the deliverable against source facts, quantities, omissions and related decisions. Accept equivalent language.
- **3.5** WHEN validating a generated test, THE SYSTEM SHALL check a worked reference, a materially different correct solution and two credible mistakes that lose credit for different reasons. Reject ambiguous tasks, shortcuts that reach the target and checks that penalize sound alternatives. Keep unverified cases in draft.
- **3.6** WHEN a draft is ready, THE SYSTEM SHALL require author review before freezing and allow changes during review. Revalidate affected cases after edits. Generating or inspecting a draft shall never launch an evaluation or calibration pilot.

## 4. Use interchangeable tools

As a maintainer, I want to change the benchmark, agent or grading method without rebuilding the rest of the product.

- **4.1** WHEN the terminal UI or headless CLI submits the same inputs and settings, THE SYSTEM SHALL apply the same Rust evaluation rules, permission checks, run format and score calculations. OpenTUI is the intended terminal presentation. Core evaluation must work without a display.
- **4.2** WHEN configuring a run, THE SYSTEM SHALL allow independent selection of the compatible task source, generation policy, agent and model, skill attachment, execution environment, verifier, judge and aggregation rules. Show the effective choices and reject incompatible combinations before dispatch.
- **4.3** WHEN a pack can be graded entirely by deterministic checks, THE SYSTEM SHALL run it without a model judge. Support rubric-based and mixed grading where required. Estimate work from the selected stages, retry policy and trial counts. Enforce user spending limits independently.
- **4.4** WHEN I import a saved report from a supported runner, THE SYSTEM SHALL validate it and allow inspection without executing any supplied code or launching the runner. Record provenance, coverage, native scores and any missing evidence. Never invent unavailable answers or claim an official full result for a subset.
- **4.5** WHEN a second pack, runner, grader or storage option is introduced, THE SYSTEM SHALL preserve the existing review, history and comparison flow for supported operations. A data-only pack shall require no UI changes or executable extension.

## 5. Run independent trials safely

As an operator, I want every permitted worker busy without one task influencing another or gaining access to my machine.

- **5.1** WHEN a plan requires external data sharing, spending, executable checks or new permissions, THE SYSTEM SHALL verify authorization for the inputs, provider, budget and capabilities before use. Refuse unavailable isolation or exceeded limits. A changed plan requires approval for any expanded scope.
- **5.2** WHEN a trial starts, THE SYSTEM SHALL give it fresh context and an isolated workspace containing only approved inputs and the assigned skill, if any. Always exclude private grading material, sibling answers and ambient skills. Deny access to personal files, credentials and the network by default. Treat packs, instructions and outputs as untrusted data.
- **5.3** WHEN work is ready, THE SYSTEM SHALL fill and refill available slots up to current provider, workspace, budget and user limits. Bound execution and judging independently. Honor rate limits and bounded retries. Record actual concurrency separately from the requested policy.
- **5.4** WHEN work progresses, THE SYSTEM SHALL show queued, running, scoring and completed or interrupted states on the corresponding row without moving focus, even for out-of-order results. Keep progress and cancellation available during generation, execution and scoring.
- **5.5** WHEN I stop a run or a trial times out, THE SYSTEM SHALL stop affected work and owned child processes, preserve completed evidence, mark unfinished work and ignore late updates. An interrupted run must remain inspectable.

## 6. Understand every score

As an author, I want to see the answer, the expectation and the evidence behind each point.

- **6.1** WHEN I open a test, THE SYSTEM SHALL separate Test, Expected and Result. Show the assignment and sources under Test, then the permitted reference, reasoning and checks under Expected. Explain withheld references. Enable Result only after a valid score exists.
- **6.2** WHEN a model judge is used, THE SYSTEM SHALL give a fresh judge only the relevant rubric and bounded evidence for that trial. Validate its response against the selected versioned schema. Require one valid rating per applicable criterion, a reason and evidence from that trial. Reject missing, extra, duplicate or unsupported ratings. Compute totals from validated ratings and verified checks. A judge cannot overwrite a deterministic finding or the captured answer.
- **6.3** WHEN the initial mdBench rubric applies, THE SYSTEM SHALL award two points per required check across four checks. Only after all four are satisfied may two disclosed improvements add one point each. The reference earns 8/10. Show what helped, what fell short and how the actual answer earned its score.
- **6.4** WHEN displaying results under the initial mdBench rubric, THE SYSTEM SHALL average valid trials per test and then scored tests equally, with rounding only for display. Show every score, the average and coverage for both tests and trials. Count genuine zeros. Mark missing scores separately and show no average if none were scored. If grading fails, retain a way to read the answer.
- **6.5** WHEN an external benchmark defines its own metric, THE SYSTEM SHALL preserve its units, denominator, missing-data rules and aggregation. Keep incompatible metrics separate. Never impose a universal pass/fail label or convert an external score to the mdBench scale.
- **6.6** WHEN a pack supports regrading saved evidence, THE SYSTEM SHALL keep the original grading intact, link the new result to that evidence and record the changed grader or rules. Refuse regrading if required evidence is missing.

## 7. Repeat and compare fairly

As a returning user, I want to know whether the change I made helped, including which individual tests got worse.

- **7.1** WHEN a run begins, THE SYSTEM SHALL allocate a unique ID and record the time, parent, skill content or absence, suite revision, resolved settings, trials and evidence. A path change alone shall not create a new skill version.
- **7.2** WHEN I choose Rerun, THE SYSTEM SHALL use the saved skill bytes, suite and settings. New version shall let me reread or replace the file or paste a revision, warn about a different declared skill and reuse the selected run's tests without a second picker. Both actions create a new run linked to the selected parent.
- **7.3** WHEN I compare no skill, the original skill and a revision, THE SYSTEM SHALL vary only the skill condition. Match stable case IDs and frozen inputs, agent and model versions, environment, tools, trial policy, budgets, verifier and judge versions, and grading rules. Record whether the skill was available and mark its use unknown when the agent provides no evidence.
- **7.4** WHEN comparable runs are complete, THE SYSTEM SHALL show signed changes by test and overall, including regressions even when the average improves. For partial, mismatched or unverifiable runs, show the underlying results and explain why a delta is unavailable.
- **7.5** WHEN I reopen history, THE SYSTEM SHALL read local records without model calls or installed packs. Preserve earlier records through pack changes, invalid imports and interrupted writes. Identify a damaged or unsupported record without hiding valid runs.
- **7.6** WHEN saving or exporting results, THE SYSTEM SHALL redact sensitive output, label omitted or truncated evidence and exclude credentials. Reject unsafe inputs before retaining a replayable snapshot. Provide JSON results and a Markdown report with provenance and limitations.

## 8. Keep benchmarks useful as models improve

As a benchmark maintainer, I want harder work for newer models and stable comparisons for existing users.

- **8.1** WHEN I select regression, challenge or external work, THE SYSTEM SHALL distinguish frozen regression cases, evolving challenge revisions and upstream releases. Record the exact selection before the first trial. A new revision requires a fresh baseline for comparable results.
- **8.2** WHEN a case has only passed authoring checks, THE SYSTEM SHALL mark its model difficulty unmeasured. Keep the calibration policy independently versioned. Record results for the specific model, environment, policy and case revision used.
- **8.3** WHEN I explicitly authorize the initial calibration pilot, THE SYSTEM SHALL support five independent trials per test without the skill and five with it, randomize their order and conceal the condition from graders. Hold all other material settings constant and show outcomes and uncertainty.
- **8.4** WHEN at least four of five unaided trials reach the target, THE SYSTEM SHALL flag the case for review as potentially too easy. If neither condition reaches the target in any trial, flag solvability and grading for review. Incomplete pilots remain inconclusive. Apply changes only to future revisions.

## 9. Keep the terminal quiet

As a keyboard user, I want the next action to be obvious and the evidence easy to reach.

- **9.1** WHEN browsing a run, THE SYSTEM SHALL keep one focused list, stable numbering, aligned scores and short contextual controls. Offer Rerun, New version and Main after completion. Keep logs and long explanations in the reader. Returning restores the selected row and scroll position.
- **9.2** WHEN color, icons or a large terminal are unavailable, THE SYSTEM SHALL preserve focus, scores, warnings and actions in plain text. Keep selection and pending text through resizing. Never require a pointer.
- **9.3** WHEN editing pasted instructions, THE SYSTEM SHALL start in ordinary text mode, expose a keyboard toggle for optional Vim controls and preserve text and cursor across mode changes. Typing must never trigger run shortcuts.

## Acceptance examples

| Situation | Observable outcome |
| --- | --- |
| Start at 10, reduce to 8, then request 13 on a capable source | 13 distinct cases. The retained eight keep their content. Two workers still run at most two trials concurrently. |
| Run the pilot on ten cases | 100 attempts across two conditions. The suite still has ten cases. |
| Score three tests with 0, 8 and a grading error | Average 4.0 across 2 of 3. The third answer remains readable. |
| Edit a file after run 41, then select run 41 again | Rerun uses the old bytes. New version uses the reviewed edit. Both point to run 41. |
| Reorder an imported report or change its verifier | Reordering preserves matches by ID. Changing the verifier prevents a direct score delta. |

## Scope and open questions

The first end-to-end evaluation should prove the full path from reviewed skill to saved, comparable results. Validate it with one built-in pack and one independent source. Prioritize saved reports from Harbor and SkillsBench via BenchFlow before managed external execution. Record any missing provenance and respect upstream distribution terms.

**Non-goals for the foundation** include a hosted service, public pack marketplace, automatic scanning of personal directories, arbitrary executable plugins, a web dashboard and migration of prototype storage. This phase selects no dependencies and authorizes no external execution.

**Open questions for review**

1. Which agent and isolated environment should be supported first for live runs? Codex is the initial candidate.
2. Which real pack and pinned revision should supply the first external comparison? A small, skill-relevant SkillsBench subset is the initial candidate.
