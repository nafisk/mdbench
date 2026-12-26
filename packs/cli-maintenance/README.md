# CLI maintenance

Ten small Python repairs exercise decisions a release engineer has to make. Start with [Conflicting rows](conflicting-rows/task.md). A disputed name at revision 3 requires rejecting the batch, unless revision 4 resolves the conflict.

**This release is an offline simulation.** The recorded examples exercise mdBench’s data and scoring paths. They do not establish that any patch works or that these tasks distinguish model quality.

## Review a case

1. Read the assignment, incident, authoritative contract, reproduction and starter in the case folder. The task lists four requirements and two optional improvements.
2. For local review, inspect the example table and recorded outcomes in the private folder. An unlisted miss means the control is recorded as producing the expected value. Each case includes the starter, two proposed solutions and two different mistakes.
3. Run `cargo test --locked --offline --test pack` after fetching the locked dependencies. The tests check the data without applying or running patches.

Use the selected case’s public files when preparing a trial. Keep private variations, expected answers, control patches, records and every other case out of the candidate’s context. The recorded verifier has no runtime image or permission to execute code. A measured run needs a separately qualified isolated verifier and a new reviewed revision.
