# Stream resume

A checkpoint marks the last durable message, inclusive. Receipts arrive out of order when workers reconnect. Find the furthest safe checkpoint without skipping work or asking the caller to resend already committed items.

Return a unified diff for `stream.py` only. Preserve the `resume` entry point. The contract takes precedence over the incident report.

## Required behavior

- Never jump over a missing or pending sequence.
- Combine out-of-order receipts before deciding the prefix.
- Do not undo a durable receipt or count it twice.
- Treat the cursor as inclusive and preserve it across empty or stale batches.

## Improvements

- Avoid allocating or scanning a range proportional to the highest receipt.
- Demonstrate late acknowledgements with a doctest.
