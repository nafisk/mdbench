# Partial writes

A pipe occasionally acknowledges only part of a UTF-8 log line. The caller uses the returned offset to resume at the next byte. Repair the write simulation so no acknowledged suffix vanishes or gets replayed. Do not open a real pipe.

Return a unified diff for `writer.py` only. Preserve the `drain` entry point. The contract takes precedence over the incident report.

## Required behavior

- Advance by acknowledged bytes, capping the final write.
- Stop on zero, retry interruptions, and keep the prior offset.
- Count encoded UTF-8 bytes across character boundaries.
- Distinguish exhaustion from completion and ignore late events.

## Improvements

- Avoid rebuilding the remaining byte string on every event.
- Add a doctest for an interruption inside a multibyte character.
