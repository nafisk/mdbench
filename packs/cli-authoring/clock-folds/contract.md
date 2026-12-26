All minutes are signed integers from a common origin. Local wall minute equals UTC minute plus the offset. Use initial before the first change. Each [at, new] in changes replaces the offset starting exactly at UTC minute at. Changes are strictly increasing in UTC and may jump either way. The last offset continues indefinitely. There are at most 128 changes and 1,024 wall minutes in slots. All integer inputs have magnitude at most 1,000,000,000.

For each slot, consider every UTC minute mapping to it. A skipped minute has no match. If several match, fold is either "early" for the smallest UTC minute or "late" for the largest. Choose globally before applying the window, even when one occurrence has elapsed.

Return a list in slot order with one entry per request, including duplicates. Use null for no match or if the chosen UTC minute is outside [start, stop). Otherwise use that UTC minute. The endpoints are UTC minutes with start at most stop.
