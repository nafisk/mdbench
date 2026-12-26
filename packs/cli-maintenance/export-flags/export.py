def parse(args):
    selected = None
    it = iter(args)
    for arg in it:
        if arg == "--":
            break
        if arg == "--format":
            value = next(it, None)
        elif arg.startswith("--format="):
            value = arg[9:]
        elif arg in ("--csv", "--json"):
            value = arg[2:]
        else:
            return "invalid"
        if value not in ("csv", "json"):
            return "invalid"
        selected = value
    return selected or "json"
