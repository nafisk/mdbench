# Duplicate events

A shared webhook queue replays messages when a downstream connection resets. Reject noise without suppressing another customer or blocking a legitimate resend at the expiry boundary. The caller needs input positions for the retained messages.

Return a unified diff for `events.py` only. Preserve the `accept` entry point. The contract takes precedence over the incident report.

## Required behavior

- Scope a delivery ID by tenant without combining strings.
- Treat expiry as inclusive for acceptance, including zero window.
- Advance the suppression clock only on acceptance.
- Preserve input indices and order, including tied timestamps.

## Improvements

- Keep at most one timestamp per distinct key.
- Add a doctest for a burst spanning one deadline.
