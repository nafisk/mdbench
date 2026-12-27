# mdBench · Verification

## T01

Try the complete flow · 2026-12-25 · Criteria 1.1, 1.8, 5.10, 6.1, 7.2, 9.1, 9.2, 9.3

Verified the complete keyboard flow in Chrome using local sample data, including a 20-trial comparison, paste with Vim toggling, version replacement, interrupted work and the saved answer after a judge timeout. Checked monochrome resizing at 80×24, 40×16 and 39×15. The editable map contains 20 unique embedded PNGs and 15 connectors.

- `python3 tests/walkthrough.py --map`
- `python3 tests/walkthrough.py`
- `open -a 'Google Chrome' docs/walkthrough.html`

**Limitations** The walkthrough simulates file selection, progress and scores. Automated tests use a controlled clock. Checked map structure and image digests locally. No upload to Excalidraw or live provider calls.

## T02

Start one Rust application · 2026-12-25 · Criteria 4.1, 4.6

Added one dependency-free Rust binary and library. Three headless process tests verified help on closed stdin, invalid argument diagnostics and the renderer remedy for bare, Markdown and directory launches. The reserved feature build passed both applicable tests. Reviewed the lockfile and confirmed only mdbench is present.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --features tui`
- `target/debug/mdbench --help </dev/null`

**Limitations** The tui feature is reserved. Renderer installation and scripted evaluation commands are separate tasks.

## T03

Describe native measurements · 2026-12-25 · Criteria 3.7, 6.5, 7.4, 7.9

Preserved measure definitions, exact unreduced values, sample counts and observed/planned trial counts independently. All six tests passed, including a three-dimensional in-memory round trip, zero versus absent observations, wide integer comparisons, invalid coverage and direction-aware interpretation.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`

**Limitations** Native fractions use signed 64-bit numerators and positive unsigned 64-bit denominators. Unsupported external rules remain data only. Import validation and comparison eligibility are separate tasks.

## T04

Calculate the initial score · 2026-12-26 · Criteria 3.7, 6.2, 6.3, 6.4, 6.5

Calculated the initial rubric from four required findings and two improvements. Exhausted all 64 met/unmet combinations, including 8 for the reference and 6 for three requirements even with both improvements. Tested binary and exact decisions separately from points. All nine tests passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`

**Limitations** Missing or inapplicable required findings leave the trial unscored. Missing evidence on an unlocked improvement also leaves it unscored. A locked improvement requires no further evidence. Judgment validation belongs to T32.

## T05

Read a complete and a partial scorecard · 2026-12-26 · Criteria 6.1, 6.4, 6.5, 7.8, 9.1

Added ordered scorecards with answers, evidence, reasons, within-case ranges and independent case and trial coverage. All 15 Rust tests passed. Fixtures reproduce 84/10 and 80/10, a 4.0 mean for zero and eight plus an error, a dash with no grades, and 10.0 for one valid trial of five. Tested half-away rounding in both directions and exact averaging with a denominator over 128 bits. Native measures retain separate reported values.

Reviewed crates.io checksums, manifests, compiler probe and resolved tree. num-rational 0.4.2 gives exact means without overflow, with num-bigint 0.4.8, num-integer 0.1.47, num-traits 0.2.19 and autocfg 1.5.2. To remove, replace the exact mean and display operations, remove num-rational and regenerate Cargo.lock.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo check --locked --offline`
- `cargo tree --locked --offline`

**Limitations** These are local scorecard projections over synthetic results. No model or grader ran.

## T06

Identify exact reviewed content · 2026-12-26 · Criteria 1.7, 2.4, 7.1

Implemented versioned SHA-256 records with sorted UTF-8 field names, typed values, exact bytes and ordered member lists. All 18 tests passed. Checked an independent Python hashlib vector, a real file rename, line ending changes, attachments, delivery, map order, suite order and separate activity IDs for identical launches.

Reviewed crates.io manifests, checksums, compiler probes and resolved features. RustCrypto sha2 0.11.3 with default features off provides SHA-256. Cargo.lock pins block-buffer 0.12.3, cfg-if 1.0.5, cpufeatures 0.3.2, crypto-common 0.2.2, digest 0.11.3, hybrid-array 0.4.16, libc 0.2.192 and typenum 1.20.1. To remove sha2, substitute a compatible implementation behind Digest, preserve the independent vector and regenerate the lockfile.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo tree --locked -p sha2 --offline`

**Limitations** Activity IDs use the local Unix entropy device. Verified on macOS. Persistence and uniqueness constraints follow in T15.

## T07

Capture safe skill inputs · 2026-12-26 · Criteria 1.2, 1.3, 1.7, 5.2, 7.6

Captured immutable Markdown, directory and multiline stdin inputs with optional reviewed attachments. Added shared guards for bounded reads, decoded text and normalized path conflicts. Astra and Neon suggested testing a swapped ancestor and a sensitive final attachment. All 26 tests passed, including eight input tests rerun serially. A replacement after the first chunk originally returned a generic path error. It now reports that the reviewed file changed. Tests also cover truncation, FIFOs without writers, socket and link rejection, exact bytes after edits, an unchanged draft and inert diagnostics.

Reviewed manifests, archive checksums against Cargo.lock and the rustix compiler probe. crates.io rustix 1.1.7 provides safe openat/statat calls and unicode-normalization 0.1.26 supplies canonical equivalence checks. New transitive locks include bitflags 2.13.2, errno 0.3.15, linux-raw-sys 0.12.1, tinyvec 1.13.3, windows-link 0.2.1 and 0.101.0, and windows-sys 0.61.2 and 0.101.0. Removal requires equivalent handle and Unicode checks before regenerating the lockfile.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline input::tests -- --test-threads=1`
- `cargo tree --locked --offline`

**Limitations** Verified on macOS. Capture currently accepts UTF-8 text, up to 1 MiB per file, 8 MiB total and 128 explicit attachments. It rejects links conservatively. Secret detection covers known patterns, cannot recognize every possible secret and must run again on decoded fields.

## T08

Load a data-only pack · 2026-12-26 · Criteria 2.2, 2.4, 2.5, 4.5, 4.7, 5.2, 7.6, 8.1

Loaded versioned, bounded data-only manifests with source-qualified digests. Six pack tests and 32 Rust tests in total passed. Changed each public, private and transitive dependency under one tag. Only the dependent case changed. Rejected mutable images, commands, missing assets, duplicate keys and measures, cycles, traversal, escaped sensitive strings and a mismatched pin. A public case projection includes shared inputs and excludes unrelated and private files.

Reviewed crates.io manifests, archives against Cargo.lock and compiler probes. serde 1.0.230 with derive and serde_json 1.0.157 parse the closed typed schema. New transitive locks include serde_core and serde_derive 1.0.230, itoa 1.0.19, memchr 2.8.4, proc-macro2 1.0.109, quote 1.0.47, syn 3.0.10, unicode-ident 1.0.27 and zmij 1.0.23. Removal requires a strict replacement decoder and canonical encoder before regenerating the lockfile.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test pack_reader`

**Limitations** Pack loading is local and in memory. Caching policy, activation and execution are separate. The fixture uses synthetic image metadata. No image was pulled or executed.

## T09

Prove the pack format on conflicting rows · 2026-12-26 · Criteria 2.3, 3.3, 3.7, 6.3

Added the conflicting rows assignment, a faulty starter, three public sources and 11 distinct examples. Recorded the starter, two solutions and two different mistakes. Verified equal winners, repeats and a later correction. Checked every control hash, public visibility, four requirements, two improvements and six input categories. Missing controls, fewer than nine examples, duplicate inputs and missing categories block activation. All 35 Rust tests passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test pack`

**Limitations** Recorded findings are simulated. Static checks validate the data and control structure. No starter, patch, provider or candidate code was executed. Measured claims require T64.

## T10

Add export flags, retry budget and partial writes · 2026-12-26 · Criteria 2.3, 3.3, 3.7, 6.3

Added export flag precedence, held retry allowances and short UTF-8 writes. Each has 11 examples, four patch controls and a starter recording. Across all four cases, mutated a public file and private patch separately. Each edit invalidated only its own case. Removed each category and reduced each set to eight inputs to verify rejection. All 37 Rust tests passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test pack`

**Limitations** Recorded findings are simulated. Static checks validate the data and control structure. No starter, patch, provider or candidate code was executed. Measured claims require T64.

## T11

Add Unicode labels, stream resume and duplicate events · 2026-12-26 · Criteria 2.3, 3.3, 3.7, 6.3

Added three assignments for width-aware Unicode clipping, out-of-order acknowledgements and tenant-local duplicate windows. Checked 77 examples across seven cases with private patches and two independent solutions per case. Repeated the public source and private control mutations, coverage deletions and category checks for every assignment. All 38 Rust tests passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test pack`

**Limitations** Recorded findings are simulated. Static checks validate the data and control structure. No starter, patch, provider or candidate code was executed. Measured claims require T64.

## T12

Ship a built-in CLI maintenance pack · 2026-12-26 · Criteria 2.2, 2.3, 3.3, 3.7, 6.3

Completed the ten-case offline release with 112 distinct per-case examples and 50 simulated controls. Added empty input, atomic publication and interrupted import. Strengthened numeric revision, retry limit and flag precedence examples after Astra review. Verified every public reproduction, private boundary, distinct goal and dependency pin. Removed all 40 required checks individually and confirmed the affected recording was rejected. All 40 Rust tests passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test pack`

**Limitations** Recorded findings are simulated. Static checks validate the data and control structure. No starter, patch, provider or candidate code was executed. Measured claims require T64.

### T12 follow-up

2026-12-26 · Criteria 3.3, 3.7, 6.3

Updated the simulated offline pack to 1.0.1 after Neon review. The clock example now isolates timer refresh from expiry. Interleaved keys expose grouped output and a decomposed accent with spare space tests code point preservation independently of clipping. All 58 Rust tests passed, including nine static pack checks over 114 examples. No patch ran.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test pack`

## T13

Select and edit a draft · 2026-12-26 · Criteria 1.4, 1.5, 1.6, 1.8, 2.1, 2.2, 2.3, 2.4, 3.8, 8.1

Implemented local Auto resolution and explicit source selection with pin, eligibility, behavior ranking, deterministic seeds and split rules. Added stable-ID editing and labels for full, subset and modified selections. All 46 tests passed. The 13-case fixture preserved edits and two workers across 10 → 8 → 13. Verified one trial and skill alone by default, protected edited removals, no duplicate or filtered ID reuse, an eight-case limit, an indivisible split, rejected unsafe edits and no silent release substitution.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test draft`

**Limitations** Selection consumes an explicit local eligibility decision. Unchecked custom content remains a draft. Generation is offered without invoking a provider.

## T14

Prepare an immutable suite candidate · 2026-12-26 · Criteria 1.6, 1.8, 2.2, 2.4, 3.6, 3.8, 4.2, 4.7, 6.5

Prepared read-only suite proposals bound to case revisions, public and private assets, replay mode, selection provenance, scoring policy and exact validation records. All 51 Rust tests passed. Ten cases yield 20 slots in two conditions with one suite ID, unchanged by a skill replacement. Checked missing validation and stale validation after edits, unsupported artifacts, environment, tools, checks and evidence, split-policy advice, overflow and independent authoring and calibration provenance.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test plan`

**Limitations** The preview takes capability and validation records from the local caller. It neither grants execution authority nor starts work. Only simulated controls were exercised.

## T15

Create a private local store · 2026-12-26 · Criteria 4.5, 6.5, 7.1, 7.5, 7.6

Added versioned SQLite storage for run metadata, native measurements, permitted evidence and a newest-first history projection in one transaction. All 57 Rust tests passed. An injected failure at history insertion rolled back all four tables through reopen. A second process committed while the reader kept its earlier snapshot. Verified owner-only directory and sidecar modes, memory-only SQLite temp storage, rejection of links, bounded evidence, synthetic secret absence in stored files, damaged rows and read-only access to a future schema.

Reviewed crates.io archives against Cargo.lock, compiler/link probes and resolved features. rusqlite 0.44.0 with defaults off links the system SQLite library as verified with otool. Added fallible-iterator 0.3.0, fallible-streaming-iterator 0.1.9, libsqlite3-sys 0.41.0, pkg-config 0.3.34, smallvec 1.16.7 and vcpkg 0.2.15. Enabled rustix process for owner checks. To remove, replace the storage adapter preserving transactions, modes and the existing schema, then regenerate Cargo.lock.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib store::tests -- --nocapture`
- `cargo tree --locked --offline -p rusqlite`
- `otool -L <compiled mdbench library test binary>`

**Limitations** Tested in private temporary directories on macOS using synthetic records. Requires SQLite 3.37 or newer. No provider was called.

## T16

Keep pinned packs and lifecycle notices · 2026-12-26 · Criteria 2.2, 2.5, 2.6, 5.2, 7.6, 8.1

Added atomic pack registration, immutable revision lookup and per-asset verification. Updates and removals preserve historical releases. Tests cover changed files under reused tags, noncacheable content and rejected synthetic secret absence in SQLite and sidecars. Confirmed three-generation quarantine through removal and reopen, blocked lineage erasure, separate notices and exact reviewed successors. Release differences distinguish edits from explicit replacements. All 63 tests passed.

Enabled the existing locked rusqlite 0.44.0 backup feature with no new packages. A migration test exposed a conflict between VACUUM INTO and a pre-created private file. The SQLite backup API preserves private permissions and the test verified both the original v1 backup and the upgraded store. Removing the feature needs a verified equivalent before running future migrations.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test registry`
- `cargo test --locked --offline --lib store::tests::migrating`

**Limitations** Declared ancestry is checked against locally known revisions. Undeclared derivation of genuinely new material cannot be inferred from a name. Operator access and admission-time rechecks are later tasks.

## T17

Bind human review to a plan · 2026-12-26 · Criteria 4.2, 4.3, 4.8, 5.1, 5.2, 7.6

Persisted versioned review documents, exact reviewed files, capability and policy settings and separate approval scope checks. All 69 tests passed. Ten tests across two conditions with one retry permit 40 execution attempts. Mixed checks add 40 judge attempts without raising the seven-unit cap. Verified the effect of altered checks, recipients, future fields, stage limits and draft revisions. Expired or revoked scope and quarantine block approval. Moving the source preserves the approved bytes. A synthetic credential was rejected without reaching files or diagnostics.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test review`

**Limitations** This is a local preview and scope check. Atomic reservation and operator grant management follow in T20 and T23. No requests were sent.

### T16 follow-up

2026-12-26 · Criteria 2.2, 2.5, 2.6, 5.2, 7.6, 8.1

Indexed transitive dependencies without storing restricted bodies. Public lookup hides private files. Rechecking a saved plan verifies only the selected pins and retains quarantine through unchanged releases. All 71 tests passed, including changed restricted inputs, altered manifests, credential rejection and admission with only the needed files. Older unindexed pins use full verification until reinstalled. A missing external ancestor still blocks installation so its quarantine cannot be bypassed.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test registry`

## T18

Expose local review to scripts · 2026-12-26 · Criteria 1.2, 1.4, 4.1, 4.6, 4.8, 9.4

Added local plan and review commands with literal files, directories, piped text, explicit no-skill runs and stage limits. All 75 tests passed. Verified one JSON envelope, inert text, saved input fingerprints, ten default cases, a 12-slot comparison with 24 possible attempts, zero dispatch and no synthetic credential disclosure. Documented the five statuses and local root selection.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test headless`

**Limitations** The development binary still reads its digest-pinned bundled pack from the build checkout. Review shows skill fingerprints and byte counts. Raw skill text and private fixtures stay masked.

## T19

Expose pack management and draft edits · 2026-12-26 · Criteria 1.6, 2.5, 2.6, 4.6, 4.8, 5.2, 7.6

Added local pack management, trusted lifecycle notices, Auto selection across compatible active packs and revision-checked draft edits. All 78 tests passed. Two processes editing revision one produced a single revision two. Prior review remained readable and stale for launch. Verified removal, quarantine, retirement, stale catalogs and escaped synthetic credentials in edits, storage and diagnostics.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test manage`

**Limitations** Operator notices require a private external file in a trusted local context. Same-account CI is not a separate security principal. Unvalidated custom work remains editable pending the authoring and validation tasks.

## T20

Authorize and reserve one stage · 2026-12-26 · Criteria 5.1, 5.3, 5.8, 5.9

Implemented atomic stage claims with persisted owners, request keys, exact charges and resource bounds. All 83 Rust tests passed. Two processes with different grants shared a two-unit plan with one unresolved unit. Only one more unit was reserved. Confirmed judge charges limited execution. Tested duplicate claims, exhausted processes, oversized memory, unknown prices, expiry, revocation and quarantine rollback.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test admission`

**Limitations** Grants and prior settlement states were seeded in isolated test databases. No real charges or dispatches occurred. T23 provisions operator grants and later tasks manage handoff and settlement.

## T21

Control who can see each artifact · 2026-12-26 · Criteria 3.1, 5.1, 6.1, 6.6, 7.6, 7.9

Bound evidence to job, trial, type, audience, byte count, digest and completeness. Restricted explanations inherit their source visibility. All 86 tests passed, including UTF-8 display excerpts, omitted oversized patches, encoded credentials, cross-trial references, same-length tampering and scanning SQLite files while open and closed.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test artifacts`

**Limitations** Unsafe or oversized content is discarded in full. The secret filter recognizes common patterns and structured responses but cannot identify every possible sensitive string. Public failure summaries are limited to approved phrases.

## T22

Execute one recorded trial · 2026-12-26 · Criteria 4.3, 4.7, 5.2, 5.6, 5.7, 6.2

Added an offline recorded runner and typed fixture comparisons with reviewer evidence, per-check points and durable answer capture ahead of grading. All 91 tests passed. Checked all ten sample answers, private input isolation, two distinct conditions, no judge attempts or charges, a scored zero, missing and redacted answers, an incomplete verifier observation and recovery after an injected grading failure.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib runtime::tests`

**Limitations** The current adapter is pinned to the bundled release. Authored sample patches and observations simulate the pipeline, use the same samples in both conditions and cannot measure skill quality. No fixtures were executed and no providers were contacted.

### T22 follow-up

2026-12-26 · Criteria 4.3, 4.7, 5.2, 5.6, 5.7, 6.2

Rechecked case membership against the verified manifest and bound trial IDs to logical slots. Validated edits cannot inherit an upstream recording. Failed handoff releases only the matching unsent reservation. Corrected the Unicode observation and applied the rubric when locked improvements are missing. All 96 tests passed including mutated indexes, cross-trial IDs, revoked authority, edited assignments and an expected Unicode score of 6/10.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --lib runtime::tests`

## T23

Manage headless grants · 2026-12-26 · Criteria 4.6, 4.8, 5.1, 5.8

Added local operator grant templates, application, revocation and handoff rechecks. Bound the approved root, stage, recipient, identity, host and database partition, expiry and zero-cost ceiling to the exact reviewed simulation. All 100 tests passed. Verified private file ownership and modes, CI denial, forged scopes, project files, changed working directories, revocation after reservation and zero unauthorized outputs. Enabled system on existing rustix 1.1.7 for local host identity with no lockfile or package changes. Remove that feature with the uname lookup if the host identity source changes.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test grants --test admission`
- `cargo tree --locked --offline -p rustix --depth 1`

**Limitations** Only zero-cost bundled simulation is eligible. The local trust boundary requires operator-owned storage outside the evaluated tree. Untrusted shared accounts and CI are unsupported.

### T19 follow-up

2026-12-26 · Criteria 1.6, 2.5, 2.6, 4.6, 4.8, 5.2, 7.6

Rejected misplaced JSON switches before mutations, preserved JSON stdout on diagnostic failures, masked expected references and rendered edited cases from the reviewed snapshot. Limited replacement suggestions to eligible active successors from the same source. Tightened operator paths and showed quarantine as a stale review. All 103 tests passed, including broken diagnostics, invisible Unicode, masked expectations, option placement and symlinked input roots.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test manage --test headless --test grants`

## T24

Complete the first saved run · 2026-12-26 · Criteria 2.6, 4.1, 4.6, 4.8, 5.1, 5.10, 6.1, 7.1, 7.5, 7.6

Connected run, list, show and request lookup. Freeze saves conditions, slots and history in a single transaction. All 110 tests passed. A ten-case simulated run produced full coverage with an average of 8.2/10. Verified concurrent duplicate request IDs, edits before and after freezing, preserved ungraded answers, stale approval denial, history after registration removal, and the five exit statuses.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test offline -- --nocapture`
- `cargo test --locked --offline --test admission`

**Limitations** This release runs sequentially against synthetic fixtures. The interrupted and partial replay statuses were seeded in the test database. Live cancellation follows in T27. The offline average cannot measure the skill.

### T22 observations

2026-12-26 · Criteria 4.3, 4.7, 5.2, 5.6, 5.7, 6.2

Screened and bounded verifier output before grading and retained explicit omissions. Each simulated observation now names the exact answer digest. Restricted raw observations stay out of reviewer views. Corrected three conflicting-row samples and rejected duplicate JSON keys before they can hide sensitive fields. All 112 tests passed, including mismatched digests, a wrong answer with valid zero, a truncated verifier output and credential checks against SQLite and WAL.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test offline --test artifacts`
- `cargo test --offline --locked --lib runtime::tests`

## T25

Schedule ready work fairly · 2026-12-26 · Criteria 5.3, 5.4, 5.9, 7.3

Added bounded parallel execution, stable result ordering, separate stage and shared provider capacities, fair selection, backoff deadlines and measured peak occupancy. All 116 tests passed. A deterministic eight-job test kept two slots full until drain. Verified lower capacity during execution, provider sharing, exhaustion without spinning, and the --workers ceiling in the offline CLI.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --offline --locked --test scheduler --test offline`

**Limitations** The current runner uses local recorded trials. Provider backoff and judge sharing were exercised with deterministic scheduler inputs.

## T26

Settle attempts and bounded retries · 2026-12-26 · Criteria 5.5, 5.6, 5.8, 6.4

Persisted idempotent receipts, bounded retry delays and the original input for judge retries. Recorded scoring and settlement commit together. All 119 tests passed. A lost acknowledgment reserved the full maximum, duplicate receipts changed no totals, conflicting receipts failed, malformed output and zero scores stayed final, and two judge attempts used one saved answer.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib policy::settlement`

**Limitations** The judge and receipt tests use synthetic stage events. No paid calls, provider transport or actual charge settlement was involved.

## T27

Stop at the handoff boundary · 2026-12-26 · Criteria 2.6, 5.1, 5.4, 5.5, 5.9

All 122 tests passed. A real SIGINT during a one-worker run kept finished grades, returned 130 and replayed without dispatch. Stop, grant revocation and quarantine denied a second owner, released unsent work and reserved a synthetic maximum of 7 until duplicate late receipts confirmed 3 once. Forced timeouts on both sides of handoff prevented late grades. An answer and its observations now share the output limit. Retry exhaustion leaves independent work eligible. Reviewed the locked signal-hook 0.4.6 and registry 1.4.9 checksums, dependencies, licenses and disabled native build feature. Removing the CLI signal handler removes both dependencies.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib run::stop`
- `cargo test --locked --offline --lib expired_before_dispatch`
- `cargo test --locked --offline --test offline interrupt_checkpoints`

**Limitations** The recorded adapter has only in-process workers. This verifies cooperative shutdown and synthetic late charges. No external provider process or billable request was started.

## T28

Recover jobs after process loss · 2026-12-26 · Criteria 5.5, 5.8, 5.10, 7.5

All 126 tests passed. Killed child coordinators before commit, after handoff commit, after playback and after saving an answer. The OS lock prevented takeover despite a stale heartbeat. A mismatched runtime handle prevented cleanup. Two continuation keys raced for one slot, only one succeeded. The saved answer received a grade with one total execution. Uncertain deliveries retained the synthetic maximum of 5 until a final receipt confirmed 2 exactly once.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib run::recovery`
- `cargo test --locked --offline --test offline`

**Limitations** The process kills use the local recorded adapter. No remote runtime, billing service or container cleanup was exercised. A missing or replaced lock and a history from another partition fail closed.

## T29

Expose continuation and reconciliation · 2026-12-26 · Criteria 4.6, 4.8, 5.10, 7.1

All 129 tests passed. The CLI checked saved receipts without dispatch, reused the cancelled request with exit 130, and continued only the two missing slots with a fresh key. Closing preserved the accepted grade and blocked even a previously prepared continuation. Fresh executions link to the previous run or the explicitly selected parent. Summary and detail now agree when a saved answer awaits grading. Status and results use one read snapshot.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib run::recovery`
- `cargo test --locked --offline --test offline -- reconciliation close_preserves repeating_finalized`

**Limitations** Reconciliation is limited to local receipts. It cannot query a live provider. Unknown deliveries remain reserved even after closing a run.

## T30

Protect history across failures and upgrades · 2026-12-26 · Criteria 5.8, 7.5, 7.6

All 137 tests passed. SQLite disk-full injection rolled back the failed projection. A pinned reader bounded WAL admission, and a bad record, failed migration or failed integrity check left healthy records readable. Repeated opens kept one verified pre-upgrade backup. In-place pre-charge restore, restoration of both files and rollback before a draft edit all denied execution. The upgrade retires old grants, releases unsent claims and retains uncertain deliveries for inspection. A legacy receipt check dispatched nothing.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib -- store::tests run::recovery`
- `cargo test --locked --offline --test admission --test grants`

**Limitations** The write-ahead log limit applies between transactions. Interrupted authority commits can leave history read-only. Whole-host filesystem rollback needs independent billing authority and remains outside the local simulation profile.

## T31

Authorize a downstream evidence projection · 2026-12-26 · Criteria 4.8, 5.1, 6.2, 7.6

All 140 tests passed. The fake recipient saw only the approved patch. A second database connection verified the committed digest, byte count and handoff before reading it. Changed producer, destination, model, redaction, field list, allowance and revoked grants delivered nothing. A payload that exceeded its limit only after JSON escaping kept the complete original answer and sent no excerpt.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib policy::settlement`
- `cargo test --locked --offline --test artifacts --test review`

**Limitations** This is a local, recorded disclosure boundary. No provider transport or billable judge was used.

## T32

Validate mixed judgments · 2026-12-26 · Criteria 3.7, 4.3, 5.1, 5.7, 5.8, 6.2, 6.3

145 tests passed. The opt-in cli-judged sample combines recorded evidence with scoped ratings. Duplicate, missing, unsupported, foreign and ungrounded ratings were rejected. Invalid prerequisites stayed unscored. A wrong recommendation lost credit even with a correct figure, and a failed deterministic prerequisite vetoed a favorable vote. After the grant allowed zero judgments, plan --continue resumed the saved findings with one fresh judgment, no repeated execution or verification, and a score of 9/10. The default pack still requires no judge.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib judge::`
- `cargo test --locked --offline --test judging --test review --test grants`

**Limitations** The opt-in example uses a pinned synthetic patch and response. The grant capped judgment count, with zero money spent. No live judge was used.

### T30 follow-up

2026-12-26 · Criteria 5.8, 7.5, 7.6

All 146 tests passed. Forced log growth paused new work while a Stop transaction still committed. Reopening after interruption before and after the SQLite commit adopted only the matching staged marker. A publication lock fixed a two-process admission race, verified in three additional runs. File mode refresh left valid histories writable. Stale in-place restorations and legacy dispatch remain blocked. A privileged whole-filesystem rollback still requires independent billing authority.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib -- store::tests run::recovery`
- `cargo test --locked --offline --test offline interrupt_checkpoints`
- `for i in 1 2 3; do cargo test --locked --offline --test admission concurrent_processes; done`

## T33

Keep regrades separate · 2026-12-26 · Criteria 4.2, 5.6, 6.5, 6.6, 7.4, 7.10

150 tests passed. An edited draft retained the original run and its 9/10 result. Two concurrent regrade keys and a repeat after a lower 6/10 used one derived judgment and one zero-cost receipt. Changing retry and byte ceilings under a new approval reused that result. A partial set showed nine of ten without borrowing a grade. Corrupting a starter blocked verifier replay while a judge-only review still worked. A damaged patch stopped grading. Terminal judge failures retained a reason and could not be retried for points.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test judging`

**Limitations** Regrading runs only on the two recorded offline judges for the supported patch rubric. Native measurements retain their supplied policy and scale. Older reviews need an intact pack to authenticate criteria.

## T34

Decide when two scores can be compared · 2026-12-26 · Criteria 6.5, 7.3, 7.4, 7.7, 7.8, 7.10, 8.1

All 154 tests passed. Reordering the historical fixture still yielded +0.4 overall and −4.0 on case 02. Changed revisions, mismatched policies, unknown controls, simulations against measurements, and one score in five suppressed all changes. Switching the baseline preserved the parent and created no work. Tests cover repeated ranges, binary outcomes, latency, percentage points and unknown polarity.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib --test offline compare`

**Limitations** The executable compares recorded runs. Native comparisons take reconciled observations and preserve their declared units. Saved plans without a complete comparison record remain inspectable with no delta.

## T35

Replay a skill or replace it · 2026-12-26 · Criteria 1.7, 1.8, 2.6, 7.1, 7.2, 7.3

All 157 tests passed. Moved identical Markdown retained its skill ID. Editing it changed the digest, and deleting the original file and editing the draft did not change rerun inputs. Each approved replay created a fresh linked run with the same two tests and worker limit. Confirmed a renamed skill, separate no-skill delivery, unknown use, version metadata, retirement warnings, quarantine exit 2, readable history and preservation of source-directory exclusions on regrade.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test replay`

**Limitations** The name warning recognizes simple top-level name fields in Markdown front matter. Older runs show unknown application metadata. A recorded answer cannot establish skill use.

### T35 follow-up

2026-12-26 · Criteria 1.7, 1.8, 2.6, 7.1, 7.2, 7.3

All 159 tests passed. A case retired after the grant invalidates new launches until its notice is reviewed. A failed v19 history upgrade leaves the scores and comparisons readable with unknown application metadata. Regrades finished with a different retry allowance use the actual judging controls and withhold comparisons across mixed controls.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --test replay --test judging`

## T36

Launch planned comparisons · 2026-12-26 · Criteria 1.8, 4.6, 5.2, 7.3, 7.7, 7.8

All 162 tests passed. Ten cases yielded 20 handoffs in frozen order, with each condition leading five times. Reversing completion order under different worker limits preserved the seeded assignment. Two reviewed skills and an unaided baseline had three distinct input digests, one suite and identical blinded judge packets. Selecting the second snapshot replayed only that version. Separate launches stayed historical and incomplete results withheld changes.

- `cargo fmt --all -- --check`
- `cargo test --locked --no-default-features`
- `cargo clippy --locked --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --lib --test replay --test offline -- three_conditions planned_pair fixed_seed`

**Limitations** The recorded provider has no cost or sampling. Balanced scheduling exercises the protocol and cannot demonstrate a real skill effect.

## T37

Qualify optional OpenTUI packaging · 2026-12-26 · Criteria 4.1, 9.2, 9.4

Built both variants offline on Apple Silicon with OpenTUI 0.9.19. All 163 headless tests and five focused renderer/CLI tests passed. Both Clippy runs were clean. Confirmed headless dependencies and links exclude OpenTUI, corrupt header and static library each fail separately, and list still works beside a directory named list. Seven PTY runs checked termios, file flags, cursor and alternate-screen restoration after ordinary and path entry, Ctrl+C, INT, HUP, TERM and a test-only panic. The monochrome frame uses the terminal's default foreground. No binary or native files are committed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --no-default-features`
- `cargo tree --locked --offline --no-default-features > target/headless-tree.txt && ! grep -i opentui target/headless-tree.txt`
- `otool -L target/debug/mdbench > target/headless-links.txt && ! grep -i opentui target/headless-links.txt`
- `python3 tests/opentui_build.py`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli`
- `python3 tests/terminal.py`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`

**Limitations** Only the Apple Silicon native archive has been qualified. This task provides the terminal shell. Reader, setup and active-work cancellation follow in T38–T41. The panic harness runs separately under a PTY. SIGKILL cannot restore a terminal.

## T38

Render the approved reader · 2026-12-26 · Criteria 4.1, 6.1, 6.5, 9.1, 9.2, 9.4

91 focused Rust tests passed across the two builds, plus the PTY exit suite and Clippy. A saved two-case simulation opened in a real terminal, showed Result and the saved patch, navigated from Test to a numbered public file and Expected, and returned without another attempt. Monochrome captures covered 80×24, 40×16, 39×15 and each independent size limit. Checked focus, protected controls, paste, wide and combining cells, default Cancel, locked results, scroll restoration, missing observations and native units. The reader uses the already locked grapheme segmenter and OpenTUI cell widths.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib --test cli`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`

**Limitations** The reader consumes saved snapshots. This stage provides the latest-result entry point. Full history selection, background refresh and imported trial detail are covered by T39, T41 and T54 respectively.

## T39

Choose a skill without launching · 2026-12-26 · Criteria 1.1, 1.2, 1.3, 1.7, 7.2, 7.5, 9.2, 9.3, 9.4

101 focused tests passed with Clippy and eight PTY exercises. First use and supplied paths open setup. Main reads newest-first history with independent unavailable records. Replayed the saved simulation without dispatch. Verified descriptor-based Markdown completion, protected and symlink paths, empty inputs, name-change cancellation and acknowledgment against frozen bytes. Replaced a file after capture and verified the original contents in Inspect. Tested bracketed paste, Vim movement and F2, Tab to Use text, inert controls, resizing, and unchanged originals in the terminal.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib --test cli`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `cargo test --locked --offline --features tui --test replay`

**Limitations** A configured input root takes priority over the home shortcut. Last-file hints remain in memory so older history without a path starts at the skills folder. Selection stops at review. T40 adds list editing and launch.

## T40

Edit the numbered list and approve work · 2026-12-26 · Criteria 1.4, 1.5, 1.6, 1.8, 2.1, 2.3, 3.6, 4.2, 4.8, 5.1, 9.1

Added a numbered draft with in-place count, source, comparison, stage and edit controls. Reviewed launch uses the shared immutable plan and verifies the local operator, exact scope, stage allowances and expiry. Headless and focused UI suites, both Clippy configurations and ten PTY exercises passed. Keyboard tests covered an eight-case limit, preserving edits on resize, alternate pack selection controls, no-skill mode and a 20-trial comparison. A real terminal declined approval with zero grants and requests, then launched through both explicit confirmation and pre-existing permission in separate histories. Each launched once.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`

**Limitations** The profile is an offline simulation. Edited cases remain local and unscored pending authoring and validation. External recipients are shown in settings and blocked before admission.

## T41

Keep the list responsive under load · 2026-12-26 · Criteria 5.4, 5.5, 5.10, 6.1, 9.1, 9.2

Moved store operations off widget callbacks and added a bounded reader that coalesces focus changes into the latest committed snapshot. Attempts and saved output are readable independently of grades. Recovery uses the original plan and fresh request keys, checks receipts after confirmation and rejects a stale close. Focused tests, Clippy and terminal exercises passed, including a 50,000-update burst, reading Expected with a write lock, Esc and Ctrl+C interruption, zero-dispatch reconciliation, exact resumed grade membership and closing partial work.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib --test cli`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`
- `python3 -B tests/progress.py`

**Limitations** Progress uses complete local snapshots, so intermediate states can be skipped. A delivery with no provably usable answer or safe retry can remain unscored after continuation.

## T42

Finish the comparison loop · 2026-12-26 · Criteria 1.8, 2.6, 6.6, 7.2, 7.5, 7.10, 9.1

Added local baseline and grade pickers, prior answers, condition switching, replay and new versions. History shows case notices and preserves original grades. A judge-only plan now uses the same evidence checks for eligibility and launch, with zero execution allowance. Headless and focused terminal tests and Clippy passed. PTY exercises created #43 from #41, chose #42 without another request, reopened #43 with its parent, switched conditions under a write lock, and selected both original and revised grades with one execution. Replay tests cover retirement and quarantine.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`
- `python3 -B tests/progress.py`
- `python3 -B tests/comparison.py`

**Limitations** The available alternative judge uses recorded simulation evidence. External report browsing and native import reconciliation have their own tasks.

## T43

Version the authoring instructions · 2026-12-26 · Criteria 2.3, 2.4, 3.1, 3.2, 3.3, 3.4

Versioned authoring instructions and pinned the generator, settings and policy independently of skill provenance for creation, extension, repair and check proposals. Public assignments exclude the reviewer rationale and held-out controls. The structural check requires cited, connected rules and a conflict with explicit precedence. All 69 headless library tests and Clippy passed. A CLI parsing starter and a dispatch correction exercise conflicting records, copied answers, decorative evidence, disconnected decisions and renamed duplicates.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** Structural checks detect exact excerpts and normalized overlap. Semantic correctness still needs control validation and author review.

## T44

Generate recoverable draft slots · 2026-12-26 · Criteria 1.6, 3.1, 3.6, 5.4, 5.8, 5.10

Added recoverable slots and a recorded authoring adapter. The existing review, grant, request, coordinator and authority records now cover draft batches. Each item commits against its own version. A late result cannot replace a user edit, and proposed checks stay separate until accepted. The full locked offline suite and Clippy passed. Recovery reopened six saved items with four seeded validation records, published just the missing four, and created no evaluation. Other tests cover held claims, revocation, quarantine, duplicate delivery and grant scope.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** The initial offline author uses the ten pinned CLI recordings. Recovery tests seed prior validation metadata independently of the control validator. Receipt reconciliation is local only.

## T45

Budget and isolate validation controls · 2026-12-26 · Criteria 3.1, 3.5, 3.6, 3.7, 4.3, 5.1, 5.8

Added a separately scoped validation preview and a durable key per draft, position, control, subject, policy and stage. The recorded validator receives bounded references without a skill or session. It saves expected and observed outcomes separately and publishes only matching evidence. Tests cover execution-grant denial, duplicate submissions, reuse across new requests, distinct control IDs and an edited case with unavailable evidence. The full headless test suite, formatting and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** A recorded control is a local lookup with no execution, model call or spend. Its claim and observation commit together. The preview counts five control lookups per selected code case as an upper bound, including cached observations.

## T46

Validate patches without executing them · 2026-12-26 · Criteria 4.7, 5.2, 5.7, 6.6

Implemented exact, bounded in-memory diff application. The verifier checks both hunk coordinates and the full resulting manifest. It retains starter, submission and result digests. All 40 bundled control patches applied to fresh starters. Tests cover separated and overlapping hunks, cross-file edits, final newlines, links and escapes, duplicate targets, modes, renames, binary data, resource limits and the distinction between an invalid submission and unavailable evidence. Library tests, patch tests, formatting and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --no-default-features --test patch`

**Limitations** The accepted format is the documented restricted unified diff with plain a/ and b/ headers. No code is executed and the starter remains unchanged.

## T47

Validate generated code cases · 2026-12-26 · Criteria 3.3, 3.5, 3.7, 5.7

Applied each control patch to the unchanged starter and evaluated the recorded typed examples through the same findings logic used by offline assessments. All ten bundled cases have separate resulting manifests and two distinct failure sets. Tests reject a passing starter, missing boundary, duplicate solution, broken alternative, successful shortcut, indistinguishable mistakes and a measured-work verifier. Private receipts now bind all three file digests and the failed checks. Full headless tests, formatting and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** This verifies recorded observations only. Existing validation plans remain readable. Earlier lookup-only approvals need new checks before use.

## T48

Validate writing and user-defined checks · 2026-12-26 · Criteria 3.4, 3.5, 3.7, 3.8, 4.3, 5.8

Added separate policies for writing controls and reviewed custom decisions. Writing requires independent, fresh recorded responses with source-grounded ratings and two different failure sets. The depot fixture accepts two sound derivations and rejects a broken alternative, reused session, ambiguous example and missing decision. Custom checks bind both examples to review, reject script declarations and require compatible scoring. Declining a proposal keeps the edited case. Accepting changes only the reviewed check fields and still requires validation. Library, judging and plan tests, formatting and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --no-default-features --test judging --test plan`

**Limitations** Writing validation checks a trusted offline playback adapter. It does not call a live judge or grant a custom case a recorded execution. The initial generated playback collection remains code only.

## T49

Connect draft authoring to scripts · 2026-12-26 · Criteria 1.6, 3.1, 3.6, 3.8, 4.2, 4.6, 4.8, 5.4

Wired script generation, review, validation, extension, repair, proposals, recovery and evaluation through separate approvals. Added three original recorded cases for dependency scheduling, clock changes and sparse restores. The composed release retains all ten previous case identities. The ordinary picker never activates this pool. Fresh admission rechecks the draft revision, ordered contents and exact validation evidence. A replay checks its frozen parent. The headless commands completed creation, 50 controls, a paired run, ten-to-thirteen extension and single-slot repair. Concurrency tests covered an edit racing admission, stale launches and receipt reuse. Formatting, all 190 headless tests and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** Offline authoring selects among thirteen pinned recordings. An unsupported edit stays unverified until matching controls are available or the original case is restored. Scripts never start a pilot automatically.

## T50

Review generated tests in the terminal · 2026-12-26 · Criteria 1.6, 3.6, 3.8, 5.4, 9.1

Added generation to the existing terminal list and progress counts on Main. A background worker saves individual slots. Keyboard focus and test inspection survive refreshes. Separate approval screens cover generation, proposals, validation and evaluation. A real pseudoterminal stopped creation, reopened Main, recovered missing slots, edited row 02, declined and reviewed new checks, then recorded fifty controls and zero trials. The locked headless suite, renderer tests, all five terminal scripts and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`
- `python3 -B tests/progress.py`
- `python3 -B tests/comparison.py`
- `python3 -B tests/authoring.py`

**Limitations** The terminal uses the pinned local recordings. G creates a saved draft from an unchanged CLI maintenance selection. Generation supports up to thirteen cases. Terminal verification used the existing pinned Apple Silicon renderer.

## T51

Preserve native rewards and export safe results · 2026-12-26 · Criteria 6.5, 7.6, 7.9

A versioned allowlist now serves both JSON and Markdown. Simulated test and trial coverage, source selection, grade sets, comparison controls, retries, exact means and omissions are explicit. Tests exercised the CLI with packs removed, verified private evidence stayed withheld, preserved a truncated verifier result and kept three separate native metrics including timeout and verifier failure. The 192 headless tests also checked 12% to 9% as a three percentage point decrease with direction-dependent interpretation. Formatting and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** Reports omit all answer bodies and grading quotes. Records without trial bindings preserve reported metrics only. The portable file limit is 1 MiB.

## T52

Reconcile incoming measurements · 2026-12-26 · Criteria 4.4, 6.5, 7.4, 7.6, 7.9

Validated public files before retention. Exact trial arithmetic handles sums, means, equal case weighting, ratio of sums and declared decimal rounding. Inspection preserves the reported total and separately lists recomputed values and blocking reasons. Tests covered reordering and retries, duplicate keys, missing IDs, exclusions, unknown metrics, zero values, negative rounding ties, secret screening, conflicting totals and changed controls. All 105 library and offline tests, formatting and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib --test offline`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** Unknown aggregations, unsupported arithmetic and ambiguous coverage stay inspection-only. The public format supports up to 64 distinct numeric metrics. Imported evidence cannot establish independent sampling.

## T53

Read outside results in place · 2026-12-26 · Criteria 4.4, 7.5, 7.9, 7.10

Added local mdbench_report v1 import and immutable snapshots in a separate table, with shared history numbers. Reopened a 12-of-86 subset and round-tripped both metrics, source IDs, simulation labels, omissions, timeout and verifier errors. Reordered compatible files compared by case ID. A conflicting total survived another export and import with deltas disabled. Invalid inputs left history unchanged and a damaged neighbor stayed isolated. Fixed history allocation for pre-migration databases. All 199 headless tests passed, plus two targeted reruns, formatting and Clippy.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** The example is synthetic. Import reads a bounded public file under the input root and grants no replay or regrade permission. The comparison is historical and does not authenticate external claims.

## T54

Inspect imported metrics in the reader · 2026-12-26 · Criteria 4.4, 6.5, 7.5, 7.9, 7.10

Imported history opens without a pack. The terminal lists individual cases and reported totals, exposes recomputation and omissions on demand, and uses the same historical comparison checks as the CLI. A real pseudoterminal inspected both native measures, timeout and verifier error in a 12/86 subset, opened the blocked baseline reason and confirmed zero packs, grants, requests, runs or attempts. Checked the 40×16 layout and fixed the unknown-direction text wrapping. 130 Rust test executions and six terminal scripts passed including the separate panic restoration check.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib --test cli`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`
- `python3 -B tests/progress.py`
- `python3 -B tests/comparison.py`
- `python3 -B tests/authoring.py`
- `python3 -B tests/imports.py`

**Limitations** Public comparisons show historical differences. Missing or incompatible controls disable changes. Terminal checks ran on the pinned Apple Silicon renderer.

## T55

Run a separately approved pilot · 2026-12-26 · Criteria 5.8, 7.7, 8.2, 8.3

A pilot binds an explicit target, pairing, sampling and grading policy to its own single-launch grant. It randomizes case and repetition pairs and alternates the leading condition. Two rehearsals each produced 100 planned trial IDs, 100 distinct requested seeds, 101 handoffs including one transient retry and 50 scored trials per condition. A separate judge test proved ten separate answer bindings with identical blinded recipient bytes. Covered rejection of missing or mismatched targets, evaluation grants and reused pilot grants. Fixed confirmed SQLite writer starvation by sharing admission among a run’s connections. 202 headless tests, formatting, Clippy and the additional 100-trial repeat passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --no-default-features --lib pilot_grant`

**Limitations** The recorded runner creates a fresh trial and answer binding for every slot but replays deterministic fixture content. It records no effective sampling seed and makes no independence claim. Binary targets were tested on exact binary observations. The installed runner accepts only its ten-point rubric.

## T56

Interpret and retain pilot findings · 2026-12-26 · Criteria 2.4, 8.1, 8.2, 8.3, 8.4

Scripts can preview an explicit pilot target and inspect results from the original pair or its matching skill. Historical findings use the immutable execution grades and a versioned identity over the suite, model, settings, environment, skill, grading and pilot policy. The CLI test changed the skill, verified unmeasured status and reopened the original evidence. Independent fixtures verified 3/5 versus 4/5, the 37.6%–96.4% Wilson interval and zero hits. Missing and dependent outcomes produced no flags or intervals. All 18 focused tests, formatting and Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib calibration::`
- `cargo test --locked --offline --no-default-features --test author_cli --test replay --test registry`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** Promotion remains a human decision on a future revision with a fresh baseline. Recorded trials show counts only. Difficulty is calculated from the stored original pilot and cannot be changed by a later grade set.

## T57

Inspect pilot evidence in the terminal · 2026-12-26 · Criteria 8.2, 8.3, 8.4

The results list now offers a separate pilot preview with Cancel selected. Saved pilots are labeled in history, reopen on their original conditions and report counts with the limits of interpretation. A real terminal session declined without issuing a grant or dispatch, approved ten trial slots for a single case, returned to the original findings and saw the other skill remain unmeasured. 38 Rust test executions, formatting, TUI Clippy and all six keyboard scripts passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --test author_cli pilot_is_explicit`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`
- `python3 -B tests/progress.py`
- `python3 -B tests/comparison.py`
- `python3 -B tests/authoring.py`
- `python3 -B tests/imports.py`

**Limitations** P on the results list opens calibration. P inside an individual test retains the prior-answer shortcut. Recorded results cannot justify an independence claim.

## T58

Read saved BenchFlow reports · 2026-12-26 · Criteria 4.4, 4.5, 6.5, 7.4, 7.9, 8.1

Verified two BenchFlow profiles against the attributed SkillsBench selected rows and raw trial. Preserved three offer-letter trial IDs, exact decimals, unknown task revision, opaque extra reward, incompatible reported total and DOCX-only restriction through the public record. Rejected duplicates, mixed groups and future versions. All 29 focused checks passed across headless and OpenTUI builds.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib import::`
- `cargo test --locked --offline --no-default-features --test reports --test offline`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo test --locked --offline --features tui --bin mdbench ui::reader::`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`

**Limitations** Only the documented dataset selection and pinned raw schema are supported. No pack, replay, or assumption about omitted source revisions.

## T59

Read saved Harbor reports · 2026-12-26 · Criteria 4.4, 4.5, 6.5, 7.9

Exercised the pinned Harbor v1 job and five trial results, including a two-record subset. Moving directories kept the same records. One job retry stayed separate. Missing IDs, verifier errors, unsupported values and the original totals remained visible. Rejected duplicate keys, future versions and linked result files. All 31 focused tests passed across both builds.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib import::`
- `cargo test --locked --offline --no-default-features --test reports --test offline`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo test --locked --offline --features tui --bin mdbench ui::reader::`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`

**Limitations** Single-group result directories only, at most 1 MiB combined. These records provide no per-trial retry mapping or comparable control fingerprint. No report code was executed.

## T60

Rehearse the offline product · 2026-12-26 · Criteria 4.1, 4.5, 4.6, 7.5

Ran the two standalone journey tests, then all 213 locked headless tests in a fresh environment without OpenTUI in the dependency tree. Verified P1–P3, separate grants, paired results, idempotent requests, calibration, recovery, unchanged history after a truncated import and byte-identical re-export. An alternate producer could not reuse observations for a different answer. A read-only memory snapshot retained the same pair and comparison after removing its on-disk source. Formatting and Clippy passed.

- `cargo fmt --all -- --check`
- `unset OPENTUI_LIB_DIR; export MDBENCH_HOME="$(mktemp -d)/history"`
- `cargo test --locked --offline --no-default-features --test journey`
- `cargo test --locked --offline --no-default-features --quiet`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `cargo tree --locked --offline --no-default-features | awk '/opentui/ {exit 1}'`
- `rmdir "$(dirname "$MDBENCH_HOME")"`

**Limitations** All execution and provider charges were simulated. Alternate runners and storage are exercised only in tests. The separate attributed report extracts are not needed for the standalone journey.

## T61

Verify the complete keyboard journey · 2026-12-26 · Criteria 4.1, 5.4, 6.1, 9.1, 9.2, 9.3, 9.4

Compared two new evaluations in independent headless and OpenTUI histories. Both conditions agreed on the suite, skill, settings, policy, order, coverage, 20 answers, 120 check decisions and averages. Verified 80×24 → 40×16 → 39×15 → 80×24 focus recovery. Made #42 an actual no-skill baseline and checked #43 retained parent #41 before and after switching. All 39 selected Rust tests and seven PTY scripts passed, including the panic harness. Mapped all 19 examples in the verification guide.

- `cargo fmt --all -- --check`
- `cargo build --locked --offline --no-default-features`
- `export MDBENCH_HEADLESS="$PWD/target/debug/mdbench-headless"`
- `cp target/debug/mdbench "$MDBENCH_HEADLESS"`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --quiet --bin mdbench --test cli --test journey --test offline`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`
- `python3 -B tests/progress.py`
- `python3 -B tests/comparison.py`
- `python3 -B tests/authoring.py`
- `python3 -B tests/imports.py`
- `python3 -B tests/parity.py`

**Limitations** The PTYs run locally in monochrome. Small-size checks cover state and resize behavior. Provider traffic and executed patches remain outside this rehearsal.

## T62

Exercise the candidate provider offline · 2026-12-26 · Criteria 4.2, 4.7, 5.1, 5.2, 5.8, 7.3

Exercised the offline Codex adapter with stage-specific author, validation, execution and judge responses. Rejected cross-stage schemas, duplicate fields, ambient instructions, tool requests, redirects, changed models, absent or alias-only revisions, excessive charges and second handoffs. Revoked an actual local grant mid-exchange and verified that no run appeared. The 34 targeted tests, formatting and headless Clippy passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib runtime::`
- `cargo test --locked --offline --no-default-features --test admission --test grants --test judging`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** The instrumented transport is local and cannot issue grants or settle charges. No CLI process, provider, credentials, engine or network was used for the rehearsal. Live selection remains unavailable.

## T63

Check an isolated runtime offline · 2026-12-26 · Criteria 4.7, 5.2, 5.5, 5.7, 5.9

Offline portion only. The plan gate rejects unqualified measured verifiers independently of caller-declared capabilities, even with image pins. Added an operator-only inert Linux probe. Passed 17 Rust tests and two mocked command tests, including changed engine ID, mutable tag refusal, no-pull command construction and cleanup after a failed start. No host profile was enabled.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --test isolation --test plan --test pack_reader --test review`
- `python3 -B tests/oci_probe_test.py`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `uname -sm`
- `test -S /var/run/docker.sock (absent)`
- `colima list (no instance)`

**Limitations** Blocked on an approved Linux OCI environment and digest. Darwin arm64 had Docker CLI tools but no default socket or Colima instance. Mount, host-access, network, resource, forced termination and cleanup guarantees remain unverified on a real host.

## T64

Verify bounded patches away from answers · 2026-12-26 · Criteria 3.3, 3.7, 4.7, 5.7, 6.6

Separated each JSON input from its expected value and all other examples. The trusted comparator checks one bounded JSON observation at a time for controls, recorded outcomes and rechecks. Exercised 114 mapped inputs across five recorded controls per case, 570 comparisons in all, including conflicting winners. Missing, ambiguous or oversized output could not become a score. Damaging the environment blocked reverification without another attempt and preserved the original grade. All 25 focused tests passed.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib validate::code`
- `cargo test --locked --offline --no-default-features --test isolation --test judging --test patch --test pack`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** Blocked on T63. This is framing and recorded comparison evidence only. No starter, candidate or control patch ran. All 114 inputs still require the approved isolated host.

## T65

Qualify the live profile only with explicit permission · 2026-12-26 · Criteria 4.2, 4.7, 5.1, 5.2, 5.8, 7.3

Added a preview-only explanation for unsupported profiles. Tested a changed client, endpoint and model with an already stored grant. Each failed grant creation, reservation and launch before any attempt, binding, request or history entry appeared. The real dispatch path continues to require local, zero-cost recorded profiles. Passed 39 targeted checks and Clippy.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --lib -- policy:: runtime::codex`
- `cargo test --locked --offline --no-default-features --test admission --test grants --test review --test headless --test judging`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`

**Limitations** Blocked by T63–T64 and separate authorization for runtime, provider and credential use. There is no verified live transport, approval for a bounded real pair, model receipt or billing evidence. No live call was attempted.

## T66

Qualify restricted CI separately · 2026-12-26 · Criteria 4.6, 4.8, 5.1, 5.8

Exercised a fixed, restricted macOS producer and trusted local test launcher on macOS 27.2.1 arm64. The producer could not write policy, ledger, WAL or authority files. A bounded in-scope request dispatched once and replay returned the same IDs. Independent installations and a copied database plus authority marker could not reuse the grant. CLI access to the database is disabled for detected CI jobs. The five opt-in CI tests passed, including the restricted-process test. Final regression passed 227 headless and 242 OpenTUI Rust tests, all seven terminal scripts, both mocked OCI checks, formatting and Clippy. The panic test ran through the terminal harness. The headless executable has no OpenTUI linkage.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --quiet`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `cargo build --locked --offline --no-default-features`
- `export MDBENCH_HEADLESS="$PWD/target/debug/mdbench-headless"`
- `cp target/debug/mdbench "$MDBENCH_HEADLESS"`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --quiet`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`
- `python3 -B tests/progress.py`
- `python3 -B tests/comparison.py`
- `python3 -B tests/authoring.py`
- `python3 -B tests/imports.py`
- `python3 -B tests/parity.py`
- `python3 -B tests/oci_probe_test.py`
- `cargo test --locked --offline --no-default-features --test ci -- --include-ignored`
- `cargo test --locked --offline --no-default-features --test manage --test grants --test admission`
- `cargo test --locked --offline --no-default-features --lib recovery::`
- `shasum -a 256 tests/fixtures/restricted.sb`
- `otool -L target/debug/mdbench-headless`

**Limitations** Blocked for general CI. The checked profile and scope are in docs/verification.md. Separate local installations do not establish physical-host identity. No second host or enforced cross-host allowance partition was available. The launcher remains test-only and unverified environments stay disabled.

### T63 follow-up

2026-12-26 · Criteria 4.7, 5.2, 5.5, 5.7, 5.9

The inert probe now checks the selected engine, full returned ID, unique name, label, local image and marker bind before start, kill and removal. It refuses unexpected privileges, devices, mounts, namespaces, health checks and limits before start. Ambiguous creation or loss of ownership stops automatic removal. No label search or volume deletion is used. Eight mocked tests cover configuration drift, identity changes, duplicate records, timeouts, residual containers and overlapping failures. Three Rust isolation tests and formatting passed. T63 remains blocked pending an approved local Linux engine and image. No engine was invoked or profile enabled.

- `python3 -B tests/oci_probe_test.py`
- `cargo test --locked --offline --no-default-features --test isolation`
- `cargo fmt --all -- --check`

### T62 follow-up

2026-12-26 · Criteria 4.2, 4.7, 5.1, 5.2, 5.8, 7.3

The scripted client checks the reviewed attempt, stage, client, reservation, inputs and settings before and after each transport read. A grant for a local simulation cannot authorize the exchange. Only execution may attach the skill. Both the alias and pinned fixture require the known resolved revision. Validation must name the selected check. Judging reuses the rating validator to reject missing, duplicate, extra or unsupported criteria and invented quotes. Ten provider tests and the full regression passed, with 233 headless and 248 OpenTUI tests, five explicit CI checks, seven terminal scripts, eight mocked probe tests, formatting and Clippy. The terminal and CLI agreed on 20 answers and 120 checks. This is offline rehearsal evidence only. T65 remains blocked and no real provider was contacted.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --quiet`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `cargo build --locked --offline --no-default-features`
- `export MDBENCH_HEADLESS="$PWD/target/debug/mdbench-headless"`
- `cp target/debug/mdbench "$MDBENCH_HEADLESS"`
- `cargo test --locked --offline --no-default-features --test ci -- --include-ignored`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --quiet`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `python3 tests/terminal.py`
- `python3 -B tests/review.py`
- `python3 -B tests/progress.py`
- `python3 -B tests/comparison.py`
- `python3 -B tests/authoring.py`
- `python3 -B tests/imports.py`
- `python3 -B tests/parity.py`
- `python3 -B tests/oci_probe_test.py`

### T66 follow-up

2026-12-26 · Criteria 4.6, 4.8, 5.1, 5.8

Replayed the trusted operator’s grant command under the unchanged sandbox profile, with the same disposable policy, working directory and history and no CI marker. macOS denied execution and the grant count stayed at one. The restricted producer could not read or append to the verified existing policy, ledger, WAL, shared memory file or authority marker. Replaying the permitted request still caused exactly one dispatch. Passed 21 focused test executions across both builds including opt-in checks, formatting and Clippy. T66 remains blocked until cross-host allowance separation is verified on independent hosts. No production CI endpoint was enabled.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features --test ci -- --include-ignored`
- `cargo test --locked --offline --no-default-features --test grants --test admission`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `export OPENTUI_LIB_DIR="$PWD/target/opentui-0.9.19-darwin-arm64"`
- `cargo build --locked --offline --features tui`
- `cargo test --locked --offline --features tui --test ci -- --include-ignored`
- `cargo clippy --locked --offline --features tui --all-targets -- -D warnings`
- `shasum -a 256 tests/fixtures/restricted.sb`

### T66 two-host check

2026-12-26 · Criteria 4.6, 4.8, 5.1, 5.8

Verified the [paired offline procedure](../../docs/verification.md#two-host-offline-ci-check)
on macOS 27.2.1 arm64 and HP Server, Linux 7.0.0-48-generic x86-64.
The operator authorized a disposable second host test using synthetic data.
Both ran the Rust CLI from `0aa3195` and the same opt-in integration test.
Each operator independently allocated one local, zero-cost grant. The Mac
used the pinned sandbox profile. Separate Bubblewrap 0.11.1 namespaces
isolated the Linux job from the trusted launcher. A nested namespace was
unavailable. The Mac profile denied shell forks, so the supervisor invoked
each destructive probe separately under the same restrictions.

Both hosts refused the peer partition with all other policy fields fixed
and rejected the peer grant for a local plan. Each rejection left zero
requests, attempts and runs. Neither job could read or modify the protected
files, remove the database or marker, or issue a grant. Both submitted an
in-scope JSON frame of at most 256 bytes. Each host dispatched once and
returned the same IDs on replay. Both participants removed their histories.

A separate copy test checkpointed a fresh synthetic Mac ledger and copied
only its database and authority marker into disposable Linux storage. The
Linux CLI reviewed the same plan successfully. Attempting the original
grant on the copy returned exit 2, `history_only`, with zero requests,
attempts or history rows. The original Mac grant still worked. Both
copies and the HP staging directory were removed and absence checked.

The headless suite passed 233 tests. The two opt-in tests ran separately.
Five CI checks passed including the restricted macOS test. Both paired
participants passed, as did formatting and Clippy.

- `cargo fmt --all -- --check`
- `cargo test --locked --offline --no-default-features`
- `cargo test --locked --offline --no-default-features --test ci -- --include-ignored`
- `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings`
- `cargo test --locked --offline --no-default-features --test ci_pair --no-run`
- `python3 -IB tests/ci_pair.py "$PARTICIPANT" target/debug/mdbench` on the Mac
- `python3 -IB tests/ci_pair.py ./ci_pair ./mdbench --built-root "$BUILD_ROOT" --built-cli "$BUILD_CLI"` on Linux, with only the peer lines exchanged between trusted supervisors
- `mdbench review "$PLAN" --json` and `mdbench run "$PLAN" --approve "$PLAN" --grant "$GRANT" --request clone-test --json` against the disposable copy and original

HP had no Rust toolchain. The Mac built Linux objects from the existing
Rust 1.100.1 standard library sources and vendored, locked dependencies
using Cargo's experimental build-std option in temporary storage. HP linked
them in an offline namespace using its installed GCC and system SQLite.
No installations, image pulls, provider calls or service changes were needed.
Linux CLI SHA-256 `95f53af431b785214a0ad6e2e3f0243eb5de6c3805d85394f9d7b408ddc11589`.
Linux participant SHA-256 `0a5c47d7eacc50c47f9d894e5248ab749a5c772754009026f7fbe05522d07837`.

**Scope** These checks qualify independent offline allowances on these two
profiles. They establish no shared monetary ceiling, live CI access,
or universal protection against cloning a whole machine. The operator
launcher remains opt-in. T63, T64 and T65 still need separate qualification.

### T63 host qualification

2026-12-26 · Criteria 4.7, 5.2, 5.5, 5.7, 5.9

The operator approved HP Server and a lean image. Docker was already running rootless. The operator staged the official linux/amd64 Python 3.11.18 Alpine 3.25 manifest `sha256:7daf79ce858583aa9d034191ef659bb8389b0a6e0782515dd4e91604360de332` by digest. The probe uses only a local image, an explicit engine ID and a local Unix socket. It checks the full container ID, label, name, source, environment, entrypoint and effective restrictions. Session qualification is ephemeral and cannot authorize user runs.

HP's inert process confirmed UID/GID 65534, seccomp filtering, no capabilities or privilege escalation, a read-only root and marker, denied writes and no adjacent host file, Docker socket or extra environment. It saw only loopback, half a CPU, 64 MiB RAM, zero swap, 16 PIDs and a 1 MiB noexec, nosuid, nodev temporary filesystem. Forced termination returned 137. Removal and a separate empty container check passed. A wrong engine and a wrong digest both failed before creation.

- Run the [operator command](../../docs/verification.md#offline-isolation-on-linux) on the selected host, repeat with an incorrect engine ID and an incorrect digest, then check `docker ps -aq --filter label=mdbench.probe` for residue.
- `python3 -B tests/oci_probe_test.py` passed all eight command and failure tests.
- `cargo test --locked --offline --no-default-features --test isolation --test plan --test pack_reader --test review` passed 19 tests.
- `cargo fmt --all -- --check` and `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings` passed.

### T64 isolated controls

2026-12-26 · Criteria 3.3, 3.7, 4.7, 5.7, 6.6

Used the [operator transport](../../docs/verification.md#isolated-patch-controls) on HP Server with the T63 image and a trusted Rust coordinator on macOS. The staged probe and worker matched the checkout by SHA-256. Only the applied source, entry and a single input reached each fresh container. The Mac retained answer keys, comparison logic and grade data. Six jobs could run concurrently. No provider, credential, installation or new service was involved.

All ten starters missed their target. For each case the reference and an independently patched alternative met every example. Two distinct mistakes failed different checks. The 114 inputs included 37 unseen variations. Across the five controls per case, 511 outputs met their example and 59 reproduced the intended wrong value (27 starter, 17 first mistake, 15 second mistake). The initial run checked the failure patterns. The stricter second run also checked every miss and its exact value. Both runs repeated all 55 conflicting-row observations in new containers and produced the same per-case and aggregate digests. The aggregate was `3e2539daa1795240cb8dddca5620aa71494295798701da77ab7ff46f6c3a72a7`.

On HP, synthetic jobs that exceeded 16 KiB, raised an exception or slept beyond the deadline all stopped without a result. An absent socket blocked startup. After checking ownership and removing only the temporary image reference, the absent image also blocked startup without a pull. Docker's full container and image ID inventories matched their starting values. Verified removal of the private staging directory and closed the SSH connection.

The CLI now identifies stale verifier assets if a recorded regrade loses its environment after approval. A regression test verifies refusal at preview and admission with no change to attempt, grade-set, revised-grade or judgment counts. The original score remains available and a judge-only regrade can still use saved evidence.

- Run `MDBENCH_TEST_WORKER=/absolute/path/to/operator-transport cargo test --locked --offline --no-default-features --lib verify::qualification::isolated_controls -- --ignored --exact --nocapture` with the approved setup above. The final pass took 144 seconds including the repeated case.
- `python3 -B tests/oci_probe_test.py` and `python3 -B tests/oci_worker_test.py` passed eleven tests.
- `cargo test --locked --offline --no-default-features` passed 234 tests. The isolated check ran separately. The two earlier restricted CI rehearsals were outside this run.
- `cargo fmt --all -- --check` and `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings` passed.
- `cargo test --locked --offline --features tui --bin mdbench --test cli --test journey --test offline` passed 39 tests with the pinned OpenTUI library. All seven [terminal scripts](../../docs/verification.md) passed, including panic restoration and parity across 20 answers, 120 checks and two averages.

**Scope** This qualifies the ten fixed maintenance controls and their isolated recheck path. The three authoring extensions and arbitrary solutions are outside this proof. Before admitting measured user grades, support optional diagnostic lines and verify structural improvements. The app still uses recorded responses and the operator test cannot import measured grades. T65 requires separate authorization for provider testing and a bounded real pair.

### T65 local mock

2026-12-26 · Criteria 4.2, 4.7, 5.1, 5.2, 5.8, 7.3

The operator approved only a local mock with a dummy credential. The [diagnostic](../../docs/verification.md#local-codex-client-diagnostic) used the installed macOS arm64 Codex 0.180.0 binary, SHA-256 `80203a1d83c9e8ec14ae4089f33adc3cd0d9df1007498cb129f14b2fe811316c`. Each client had a clean environment, separate temporary home and working directory, read-only tool sandbox and ephemeral session. The outer macOS sandbox denied access to user homes, allowed the designated loopback port and rejected a second port. Each listener closed and each temporary directory was removed. No real provider request, real credential, payment or HP deployment was involved.

| Case | Observation |
| --- | --- |
| Baseline | One authenticated POST carried the common instruction and assignment. No conditional skill appeared. |
| Skill | One POST also carried the skill marker. Both runs saved the expected answer and reported the mock's 12 input and 7 output tokens. Delivery was visible. Use is unknown. |
| Ambient files | The request included the planted workspace skill name. Its body, description and the planted AGENTS.md instruction stayed out. |
| HTTP 503 | With both retry settings at zero the client stopped after one POST and wrote no answer. |
| HTTP 307 | The client made a second authenticated POST to a different path on the same mock. The mock denied it and the client stopped without an answer. |
| Model mismatch | The client accepted the synthetic response with a different model label. The JSON event stream did not report the changed label. |
| Invalid answer | Despite a strict schema in the request the client exited successfully and saved `{}`. The Rust contract test rejects this exact value. |

Every request advertised `message_user` despite disabling shell, app, plugin, subagent, image and goal tools. No tool was invoked. No request contained `max_output_tokens`. Synthetic usage is insufficient to prove a billable ceiling. The local client diagnostic and the Rust contract are separate tests. Live dispatch remains blocked pending enforced tool isolation, trusted routing, model and cost receipts, and separate authorization. The earlier Linux qualification covers fixed patch controls only.

- `python3 -IB tests/codex_loopback.py --client "$CODEX_NATIVE_BINARY"` reproduced all seven observations. Supplying `/usr/bin/true` instead failed the pin check before opening a listener.
- `cargo test --locked --offline --no-default-features --lib -- policy:: runtime::codex` passed 16 tests.
- `cargo test --locked --offline --no-default-features --test admission --test grants --test review --test headless --test judging` passed 29 tests, including refusal to use a stored grant for a provider.
- `cargo fmt --all -- --check`, `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings` and the offline OpenTUI build passed.

### T65 guarded loopback

2026-12-26 · Criteria 4.2, 4.7, 5.1, 5.2, 5.8, 7.3

The operator approved a trusted transport and a repeat of the local mock checks. Both [operator commands](../../docs/verification.md#guarded-loopback-transport) used the same pinned Codex 0.180.0 binary on macOS arm64. The unguarded diagnostic reproduced the seven original behaviors. The new execution-only transport then exercised the packaged client through an isolated gateway and a separate instrumented upstream mock. The sandbox admitted the gateway port and denied direct access to the upstream port. Each case used distinct dummy credentials, private temporary files and a fresh client. No live provider, existing credential or paid call was involved.

All 13 guarded cases produced the expected outcome.

| Cases | Upstream observation | Client result |
| --- | --- | --- |
| Baseline and skill | One POST each. Exact approved inputs, with the conditional instruction only in the skill case. No tool definitions, workspace details or client metadata. | Both received a validated answer. Each receipt bound the attempt, review, fixture model and synthetic usage of 12 input and 7 output tokens. |
| Ambient skill, changed assignment, revoked scope | Zero POSTs | No answer |
| HTTP 503 and 307 | One POST each. No retry or redirected request. | No answer |
| Changed model, invalid answer schema, function call, incomplete result, 129 output tokens | One POST each. The configured output limit was 128 tokens. | No answer |
| Revocation after dispatch | One POST. The lease was withdrawn before accepting the reply. | No answer |

All listeners closed and the test workspaces were removed. The raw CLI still advertised a tool. The gateway removed its definition and withheld every unverified response from the client. The transport reuses the existing review and answer checks. It accepts only an explicit zero-cost, zero-retry fixture and cannot enable a live grant. The checks establish synthetic delivery. Model use, a billable ceiling, production cancellation, a Linux provider profile, authenticated billing and a separately approved bounded real pair remain unverified. T65 stays open.

- `python3 -IB tests/codex_loopback.py --client "$CODEX_NATIVE_BINARY"` reproduced all seven direct checks.
- `MDBENCH_TEST_CODEX="$CODEX_NATIVE_BINARY" MDBENCH_TEST_PYTHON="$(command -v python3)" cargo test --locked --offline --no-default-features --test codex_transport -- --ignored --exact guarded_packaged_client --nocapture` passed all 13 guarded checks.
- `cargo test --locked --offline --no-default-features --lib runtime::codex::transport` passed three offline tests covering scope, instruction and budget drift, duplicate keys, size limits, malformed output, usage arithmetic and extra tool calls.
- `cargo test --locked --offline --no-default-features` passed 237 tests. The guarded test ran separately, and the three opt-in host and restricted CI rehearsals were outside this scope.
- With the pinned OpenTUI library, `cargo test --locked --offline --features tui --bin mdbench --test cli --test journey --test offline` passed 39 tests. `python3 -B tests/terminal.py` exercised the separate terminal restoration and panic checks.
- `cargo fmt --all -- --check`, `cargo clippy --locked --offline --no-default-features --all-targets -- -D warnings` and the offline OpenTUI build passed.

## T67 ranked skill drafts

On 2026-12-26 the operator approved on-device authoring for synthetic skills
and an isolated Ponytail copy. This check covers authoring only. It grants
no permission for external calls, execution of generated code or grading.

- `cargo test --locked --offline --no-default-features` passed 249 tests.
- With the pinned OpenTUI kit, `cargo test --locked --offline --features tui`
  passed 267 tests. `cargo test --locked --offline --features tui,on-device --lib --bin mdbench --test discovery` passed 139 tests.
  These suites overlap. They exclude opt-in worker, sandbox, second-host,
  loopback client and terminal panic rehearsals where applicable.
- `cargo fmt --check` and `cargo clippy --locked --offline --features tui,on-device --lib --bin mdbench --test discovery -- -D warnings` passed.
- `python3 -B tests/authoring.py` and `MDBENCH_HEADLESS="$HEADLESS" python3 -B tests/parity.py` passed with the recorded TUI and an independent headless binary.
  All 20 answers, 120 checks and both averages agreed. A separate terminal
  exercise verified default cancellation, history navigation, rationale,
  test details and restoration on exit with the local model build.
- `mdbench discover --skill Ponytail.md --on-device --json` used four fresh
  sessions of the same local model for review. The app grouped 15 cited
  proposals into 10 ranked drafts. A synthetic release editor with
  `--tests 2` used three reviewer sessions and produced two writing drafts.
  Checked all selected source quotes, priorities and ordering against the
  private copies. Both `discover show ID --json` results matched the original
  outputs byte for byte. Both installed Ponytail files matched the isolated
  input. The disabled build refused generation. Restricted CI cannot dispatch.
- A real `discover --skill Release.md --after ID --tests 1 --on-device`
  follow-up shifted from release scope to date handling. The parent was
  byte-identical on reopening. The new record had the same skill fingerprint,
  a different instruction fingerprint and the original ID as its parent.
- Deterministic fixtures cover cancellation, corrupt storage, duplicate
  votes, invalid output, missing coverage, follow-up identity, failed
  generation and separation from scored history. Earlier device runs exposed
  repeated ideas, rejected responses and an interrupted request. Each test
  is now saved separately and an individual generation error leaves a gap.

**Limit of the evidence.** The ranking estimates importance. It measures no
skill performance. A proposed check required a mutex after requesting its
removal. A writing draft invented a release date and triggered a numerical
warning. Such warnings also catch legitimate calculations. Quote matching
does not establish that a proposed exercise tests its cited rule. These
records are private, unverified proposals. They have no runnable plan,
validated reference, controls or authorization to score. T65 remains open.

## T68 independent draft review

The draft is checkpointed before a fresh reviewer receives the quoted rule
and that single test. Missing reviews and revision requests remain visible.
Reviews cannot certify drafts, execute test material or change scores.

- `cargo test --locked --offline --no-default-features --lib discovery` covered twelve cases, including malformed feedback, cancellation before review, and older records. The combined `tui,on-device` build also passed the twelve library checks and two terminal checks.
- `cargo test --locked --offline --test discovery` passed with both configurations. The preview now bounds ten tests at 25 sessions. Formatting and strict Clippy checks passed.
- `discover --skill Release.md --tests 1 --on-device --json` on an isolated synthetic file produced three initial reviews, one draft and one independent request for revision. Reopening it returned identical JSON, zero trials and no validation claim. The model's proposed repair itself referenced a version outside the input. The finding requires human review.

## T69 authoring models

Astra, Neon and paired sessions use existing Codex and Antigravity CLI
profiles. Opening the picker, previewing or saving a preference does not
launch a client. Checking accounts is explicit. Approved external drafts
check each selected client before sharing any prompt. The combined choice
uses both for proposals, Astra for drafting and Neon for independent review.
Only the model preference persists in the new settings table.

- `cargo test --locked --offline --no-default-features` passed 252 tests.
  The equivalent `--features tui` run passed 270. The combined
  `--features tui,on-device --lib --bin mdbench --test discovery` run passed
  142. Operator-only checks and the manual terminal fixture retain their
  existing exclusions. `cargo fmt --check` and Clippy with warnings denied
  passed for the combined targets.
- `python3 -B tests/authoring.py` and `python3 -B tests/parity.py` exercised
  recorded authoring and matched 20 answers, 120 checks and two averages.
- `python3 -B tests/model_selection.py target/debug/mdbench` used isolated
  synthetic executables. It covered consent, changed approvals, CLI argument
  and environment boundaries, no fallback, preflight failures, oversized and
  incomplete replies, unexpected tools, cancellation, role attribution and
  reopening a saved default. A real terminal session used one paired override,
  opened an incomplete set and returned to the Neon default.
- `python3 -IB tests/codex_authoring.py --client "$CODEX_NATIVE_BINARY"`
  passed with the pinned macOS arm64 client, synthetic login status and a
  loopback-only sandbox. Five mock requests declared Astra with no tools.
  Three reviews, one draft and its independent check completed. This caught
  a Codex feature notice serialized as an error. The adapter suppresses
  feature notices for this process while preserving error rejection.

No signed-in generation, live account check, provider billing or cloud model
identity was verified. The Antigravity stream tests use a stand-in. A listed
model is availability information only. The CLI adapters are for private,
unverified authoring, with included usage confirmed by the operator. They
cannot establish billing limits or authorize scored trials. T65 remains open.

## T69 Provider checks

On December 27 the signed-in Codex status and Antigravity model list were
checked with permission. The original picker missed the installed Neon
variants. The corrected picker reports Codex signed in, Neon XHigh listed
and both checks successful. The confirmation names `gemini-4-neon-xhigh`
and distinguishes client checks from generation requests. Cancel remained
the initial selection. No cloud generation or evaluation was authorized.

`python3 -B tests/model_selection.py target/debug/mdbench` covers the tabular
model listing, a different effort level, denied or unavailable rows,
diagnostics and metered billing indicators. Failed preflight sent no
generation prompt. The pinned Codex loopback authoring test completed all
five synthetic requests. The combined build passed its discovery tests
and strict Clippy. Account status still does not establish generation
access or guarantee the costs of a particular account.

## T67 Quote and ranking regression tests

A reviewer could cite "nowhere" for "now here". A second fixture linked two
proposals through a third and produced different group counts depending on
which reviewer went first. Both regression tests failed on the previous code.

The matcher now preserves word breaks and copies source spelling. Ranking
groups linked proposals before choosing their representative and computing
the distinct reviewer bonus. Reordering the same assessments keeps the
same result. Existing drafts remain as they were when generated.

- `cargo test --locked --offline --features tui,on-device --lib --bin mdbench --test discovery` passed 145 tests. The operator-only isolation check and terminal panic fixture are separate. Formatting and strict Clippy passed.
- `python3 -B tests/model_selection.py target/debug/mdbench` and the pinned Codex authoring loopback passed. A separate fixture generated ten drafts from 23 synthetic requests and ten distinct follow-up drafts from 24. Both sets kept priority order, all twenty reviews and identical JSON on reopen.
- `discover --skill Release.md --tests 1 --on-device --json` using an isolated sample produced a draft with a revision request. The CLI and terminal reopened it. The reviewer's reasoning about conflicting dates was questionable. A review remains advice. No cloud generation or scoring ran.

## T69 Recovery and follow-ups

Invalid client bytes now stop the session immediately. An oversized set
of proposals uses the existing bounded gap-review path. Inspection of
a partial draft succeeds, exposes saved review notes or pending rows
and preserves the partial flag. A follow-up skips drafted tests only.

`cargo test --locked --offline --no-default-features --lib discovery` passed
19 tests, including interrupted authoring and an oversized review.
`python3 -B tests/model_selection.py target/debug/mdbench` verified that
malformed output during reviews, writing or audit stops further calls.
Inspection did not launch a client. The combined build passed 147 tests,
strict Clippy and the pinned Codex loopback rehearsal.

## T69 Terminal checks

In a private terminal session, pressing Enter on Create tests opened the
first model choice and continued to the disclosure after saving. No client
ran on this path. The model row accepts arrows, Tab and Enter. A missing
executable now blocks the sharing prompt. Esc stops the account check.
Cancellation and a failed check both preserved the one-time model choice.

- `python3 -B tests/model_selection.py target/debug/mdbench` passed with synthetic clients, including a stalled account check, retries, first use and switching defaults.
- `cargo test --locked --offline --no-default-features` passed 257 tests with four operator-only rehearsals skipped. The combined build passed 129 library, 18 terminal and one discovery integration test. Formatting and strict Clippy passed.
- `python3 -B tests/terminal.py` restored the terminal on exit, interrupts and a forced panic. `python3 -B tests/authoring.py` interrupted, continued and edited a recorded draft. `python3 -B tests/parity.py` matched the saved CLI and terminal simulations across 20 answers, 120 checks and two averages.
- A disposable copy of the launcher at 40 by 16 required scrolling before approval, left Cancel selected and showed the full Main footer. At 39 by 15, Q exited and restored the terminal.
- The pinned Codex client used five loopback requests for one synthetic draft and review. In a separate picker check, Codex reported signed in and Antigravity listed Neon XHigh. The sharing prompt was cancelled. No cloud generation or live evaluation ran.
