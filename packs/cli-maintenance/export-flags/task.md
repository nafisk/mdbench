# Export flags

A new format selector broke batch scripts that append their own output option. Repair argument parsing without reading files or exiting. Files after the option boundary can look like flags.

Return a unified diff for `export.py` only. Preserve the `parse` entry point. The contract takes precedence over the incident report.

## Required behavior

- Preserve the default, aliases and explicit forms.
- Reject incompatible explicit choices while accepting repetitions.
- Stop option parsing at the separator.
- Return the first error, including a missing or empty value.

## Improvements

- Consume the argument sequence in one forward pass without copying it.
- Supply a doctest for a filename that resembles a flag.
