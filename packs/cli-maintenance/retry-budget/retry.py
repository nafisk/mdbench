def decide(job):
    if job["status"] not in (429, 503):
        return "stop"
    if job["attempts"] >= job["limit"]:
        return "exhausted"
    if job["cost"] > job["balance"]:
        return "budget"
    if job["delay"] >= job["time_left"]:
        return "late"
    return "retry"
