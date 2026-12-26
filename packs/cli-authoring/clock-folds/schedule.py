def resolve(job):
    out = []
    for wall in job["slots"]:
        offset = job["initial"]
        for at, new in job["changes"]:
            if wall >= at + new:
                offset = new
        utc = wall - offset
        out.append(utc if job["start"] <= utc < job["stop"] else None)
    return out
