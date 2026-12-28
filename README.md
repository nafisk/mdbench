# mdBench

Turn the instructions in a `SKILL.md` file into tests for Astra, Neon or both. Review the expected answers, run the same tasks with each model and see which checks each answer missed.

**Try the offline demo without signing in.** This scorecard uses recorded answers. Its 8.2 average hides a 4/10 on one test.

[![mdBench simulation with Conflicting rows selected among ten scored tests](docs/screenshots/scorecard.png)](docs/screenshots/scorecard.png)

<details>
<summary>Why did Conflicting rows score 4/10?</summary>

Press <kbd>Enter</kbd> on **02 Conflicting rows** to see the breakdown. The answer picked the newest revision and merged identical rows. It missed all three cases where conflicting names should have stopped the import.

[![Two checks earned two points each. The conflict check matched zero of three examples.](docs/screenshots/conflicting-rows.png)](docs/screenshots/conflicting-rows.png)

Press <kbd>O</kbd> to inspect the saved patch. If you see **Saved output unavailable**, press <kbd>Esc</kbd> and reopen it once the case finishes loading.

</details>

## Installation

Follow the [source build guide](docs/build.md) for the CLI on macOS or Linux. On Apple Silicon Macs, add the [interactive terminal](docs/build.md#optional-terminal-on-apple-silicon) for the screens above.

Run `target/debug/mdbench --help` from the repository root. The first line should read `mdbench [SKILL.md | DIRECTORY]`.

## ⚡ Preview three tests

Either build can save a local plan without running tests or contacting a model.

```sh
printf 'Keep existing flags working.\n' |
  target/debug/mdbench plan \
    --skill - --tests 3
```

The preview ends with three cases from the bundled [CLI maintenance pack](packs/cli-maintenance/README.md).

```text
01  "Export flags"
02  "Conflicting rows"
03  "Retry budget"
```

## Try the scorecard

1. Run `target/debug/mdbench` with the interactive build. If you see saved runs, press <kbd>N</kbd> for **New evaluation**.
2. Press <kbd>B</kbd> and type `Keep existing flags working.` Press <kbd>Tab</kbd> to select **Use text**, then <kbd>Enter</kbd>.
3. Press <kbd>P</kbd> to select `mdbench/cli-maintenance`. Move down to **Review tests** and press <kbd>Enter</kbd>.
4. Press <kbd>R</kbd>. Read the local simulation details to the end. Press <kbd>Tab</kbd> to select **Approve and run**, then <kbd>Enter</kbd>.

Open **02 Conflicting rows** with <kbd>Enter</kbd>. Switch between <kbd>E</kbd> **Expected** and <kbd>R</kbd> **Result**. The simulation always uses the same recorded answers, even if you change the skill.

## 🧪 Test your own skill

Start a new evaluation with a single `SKILL.md`. Press <kbd>S</kbd> to set your default to **Astra** via Codex, **Neon XHigh** via Antigravity, or both. The [optional Apple model](docs/build.md#on-device-skill-review) runs locally.

**Cloud requests share your skill and test material.** Review [what each client receives](docs/authoring-connection.md#what-gets-shared). Use existing CLI sign-ins with included usage and extra billing disabled. Drafting and answering require separate approvals.

1. Choose **Create tests**. mdBench [ranks proposals](docs/cli.md#create-tests-from-a-skill) and drafts up to ten tests by default.
2. Press <kbd>E</kbd> to review a task, its examples and three text checks. Press <kbd>F5</kbd> to validate, then save your copy.
3. Press <kbd>M</kbd> to change models for one run, <kbd>R</kbd> to preview the run or <kbd>A</kbd> to supply your own answer.

When you choose both models, they answer independently and get separate averages. mdBench [scores each answer locally](docs/cli.md#score-skill-tests-locally) by checking for required or forbidden text. For example, `+--help` checks that an answer mentions the flag. It cannot tell you whether the flag works.

Your history lives in `~/.mdbench` by default. Keep it private. The [CLI guide](docs/cli.md) covers reopening runs, comparing versions and exporting results.
