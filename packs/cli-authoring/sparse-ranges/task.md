# Sparse restore ranges

The restore CLI previews range reads for a partially cached disk image. For reproduction.json it asks for [[1, 9], [9, 11]]. The device refuses the first read and the cache already holds part of it. Repair the preview to return [[1, 3], [8, 11]]. Keep all work in memory.

Return a unified diff for `ranges.py` only. Preserve the `fetch` entry point. The contract takes precedence over the incident report.

## Required behavior

- Remove all cached coverage, including partial hits and spans covered jointly by several records.
- Split reads at absolute device block boundaries even when the requested offset is unaligned.
- Combine adjacent and overlapping requests within each block and preserve gaps in sorted order.
- Clip to the file extent and discard empty or wholly out-of-bounds reads.

## Improvements

- Document in the code why the block grid still starts at zero after a cache hit.
- Add a doctest where two cache records jointly cover a request.
