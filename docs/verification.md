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
