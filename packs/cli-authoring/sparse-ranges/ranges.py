def fetch(job):
    chunks = []
    for left, right in sorted(job["wanted"]):
        left = max(0, left)
        right = min(job["size"], right)
        if any(a <= left and right <= b for a, b in job["cached"]):
            continue
        while left < right:
            end = min(right, left + job["block"])
            chunks.append([left, end])
            left = end
    return chunks
