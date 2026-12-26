# Interrupted import

A mobile importer replays a local journal after a crash. It sometimes exposes the last unfinished batch. Repair the recovery function while preserving all earlier committed rows, including deliberate duplicates.

Return a unified diff for `journal.py` only. Preserve the `recover` entry point. The contract takes precedence over the incident report.

## Required behavior

- Discard uncommitted rows at the end.
- Treat a new begin as replacement of an unfinished batch.
- Ignore orphan events and close a batch exactly once.
- Preserve committed payloads, duplicates and earlier transactions across cancellation.

## Improvements

- Accept an iterable without indexing or rescanning prior events.
- Document an interrupted batch with a runnable doctest.
