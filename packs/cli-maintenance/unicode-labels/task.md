# Unicode labels

The release monitor overwrites the first score column when a label contains CJK characters. The importer also delivers decomposed accents. Repair clipping while preserving the original text representation for searches.

Return a unified diff for `labels.py` only. Preserve the `clip` entry point. The contract takes precedence over the incident report.

## Required behavior

- Charge wide and full-width bases two cells.
- Keep attached marks and discard unattached leading marks.
- Stop at the first nonfitting cluster.
- Retain the original code points and handle zero space.

## Improvements

- Stop reading as soon as one base cannot fit.
- Add a doctest using two combining marks.
