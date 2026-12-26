def drain(job):
    size = len(job["payload"].encode("utf-8"))
    offset = 0
    for quota in job["quotas"]:
        if offset == size:
            break
        if quota == -1:
            continue
        if quota == 0:
            return ["blocked", offset]
        offset = size
    return ["done" if offset == size else "pending", offset]
