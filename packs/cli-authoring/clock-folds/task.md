# Clock changes

The backup CLI previews one run for each requested local time. A clock change made it move an elapsed backup into the next launch window. For reproduction.json it currently returns [130, 150, 181]. The operator expects [null, 90, 181]. Repair the conversion using only the supplied table.

Return a unified diff for `schedule.py` only. Preserve the `resolve` entry point. The contract takes precedence over the incident report.

## Required behavior

- Choose the requested occurrence globally before testing the launch window.
- Apply the new offset at the precise UTC transition and reject nonexistent wall minutes.
- Preserve request order, duplicates and null positions across multiple offset changes.
- Include the UTC start and exclude the stop, even for negative minutes or an empty window.

## Improvements

- Search offsets or periods without enumerating the minutes between changes.
- Include a doctest where the preferred occurrence lies outside the window.
