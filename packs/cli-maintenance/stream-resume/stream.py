def resume(batch):
    return max([batch["cursor"]] + [n for n, state in batch["events"] if state == "ack"])
