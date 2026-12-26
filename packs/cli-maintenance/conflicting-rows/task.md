# Conflicting rows

The nightly restore now combines files from two support teams. Both can edit the same customer offline. Repair the importer so a batch never silently picks one of two different names at the winning revision.

Return a unified diff for `import.py` only. Preserve the `restore` entry point. The contract takes precedence over the incident report.

## Required behavior

- Choose the highest numeric revision per customer, even after a stale conflict.
- Collapse identical winners without reporting a conflict.
- Reject the entire batch when winning names disagree.
- Keep first-seen order across updates and when choosing which error to report.

## Improvements

- Include both conflicting source line numbers in the error.
- Include a runnable doctest for a superseded conflict.
