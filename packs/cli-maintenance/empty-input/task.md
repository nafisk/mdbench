# Empty input

A manifest containing only operator notes passed an import that requires at least one record. Fix the record selection stage and preserve exact payload spacing and physical error locations for the editor.

Return a unified diff for `filter.py` only. Preserve the `select` entry point. The contract takes precedence over the incident report.

## Required behavior

- Check required input after removing comments and blanks.
- Keep exact data values and inline markers.
- Accept exactly the limit, including the zero boundary.
- Report the original line number of the first excess record.

## Improvements

- Avoid scanning the tail after the first overflow.
- Include a doctest for a comment-only manifest.
