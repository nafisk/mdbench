# Build waves

The release CLI prints a dry run before dispatch. With reproduction.json the starter puts build and pack in the first wave. The packaging step needs the completed build, so test should get the second worker instead. Repair the planner without launching any jobs.

Return a unified diff for `planner.py` only. Preserve the `plan` entry point. The contract takes precedence over the incident report.

## Required behavior

- Choose ready jobs in name order up to capacity and release their dependents only between waves.
- Schedule each reachable job at most once and stop at completed names, even without definitions.
- Keep completed waves and report all stalled jobs, including downstream dependents.
- Report all reachable missing definitions in sorted order and withhold the entire schedule.

## Improvements

- Explain in the code why waiting jobs must compete again at each wave.
- Include a doctest where a newly ready name outranks a waiting job.
