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

## Script contract

With `--json`, stdout contains one JSON object with `version` equal to 1, `status`, `ids`, `data`, `warnings` and `errors`. Each error has a stable code and a remedy. Diagnostics go to stderr. A broken stdout stream can prevent delivery of the envelope.

| Exit | Status | Meaning |
| --- | --- | --- |
| 0 | complete | The requested operation completed, including inspection of a partial run. |
| 2 | invalid | Correct the inputs, approval or permissions. |
| 3 | partial | Some requested work could not complete. |
| 4 | failed | Operation or output failed. |
| 130 | cancelled | The user interrupted the operation. |
