def recover(events):
    saved = []
    staged = None
    for event in events:
        if event == "begin":
            staged = []
        elif event == "cancel":
            staged = None
        elif event == "commit":
            if staged is not None:
                saved.extend(staged)
                staged = None
        elif staged is not None:
            staged.append(event[0])
    return saved + (staged or [])
