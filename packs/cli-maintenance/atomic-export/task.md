# Atomic export

An export preview reports the wrong visible version after an interrupted rename. Update the state model used by the operator console. Simulate transitions only. The model must never touch real files.

Return a unified diff for `publish.py` only. Preserve the `publish` entry point. The contract takes precedence over the incident report.

## Required behavior

- Preserve the previous version on failed replacement.
- Clean up only an owned, unconsumed temporary file.
- Distinguish uncertain publication from rollback and ordinary success.
- Check the expected version first, including a missing destination.

## Improvements

- Explain the publication boundary in the code.
- Add a doctest for a sync failure.
