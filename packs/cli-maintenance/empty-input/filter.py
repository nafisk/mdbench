def select(job):
    rows = []
    for number, raw in enumerate(job["lines"], 1):
        text = raw.strip(" \t")
        if not text or text.startswith("#"):
            continue
        if len(rows) == job["limit"]:
            return {"overflow": number}
        rows.append(raw)
    if not job["lines"] and job["required"]:
        return {"error": "empty"}
    return rows
