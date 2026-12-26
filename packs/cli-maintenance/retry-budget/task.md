# Retry budget

The uploader schedules retries after a transport outage. Some earlier requests are unresolved. Repair the local decision function so a second worker cannot reserve their allowance again. It must also explain the first reason a retry is refused.

Return a unified diff for `retry.py` only. Preserve the `decide` entry point. The contract takes precedence over the incident report.

## Required behavior

- Only retry transient statuses, honoring reason order.
- Count completed attempts against the inclusive limit.
- Subtract holds and allow a cost equal to available funds.
- Require positive time after the delay.

## Improvements

- Document why an unresolved attempt still reserves funds.
- Add an executable example for a zero-cost retry.
