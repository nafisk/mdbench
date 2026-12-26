def restore(rows):
    winners = {}
    for key, revision, name in rows:
        if key not in winners or revision >= winners[key][1]:
            winners[key] = [key, revision, name]
    return list(winners.values())
