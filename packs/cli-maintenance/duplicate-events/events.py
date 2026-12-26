def accept(batch):
    output = []
    last = {}
    for index, (time, tenant, event) in enumerate(batch["events"]):
        key = event
        if key in last and time - last[key] < batch["window"]:
            continue
        last[key] = time
        output.append(index)
    return output
