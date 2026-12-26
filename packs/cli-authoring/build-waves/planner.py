def plan(job):
    needs = job["needs"]
    done = set(job["done"])
    pending = set(job["targets"]) - done
    missing = sorted(pending - needs.keys())
    if missing:
        return {"missing": missing}
    waves = []
    while pending:
        wave = []
        for name in sorted(pending):
            if set(needs[name]) <= done:
                wave.append(name)
                done.add(name)
                if len(wave) == job["workers"]:
                    break
        if not wave:
            break
        pending.difference_update(wave)
        waves.append(wave)
    return {"waves": waves, "blocked": sorted(pending)}
