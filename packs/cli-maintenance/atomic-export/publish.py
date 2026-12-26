def publish(job):
    if job["current"] != job["expected"]:
        return ["stale", job["current"], False]
    for phase in ("create", "write", "flush"):
        if job["fail"] == phase:
            return [phase, job["current"], phase != "create"]
    if job["fail"] == "sync":
        return ["uncertain", job["new"], False]
    return ["saved", job["new"], False]
