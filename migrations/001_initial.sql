CREATE TABLE runs (
    id TEXT PRIMARY KEY NOT NULL,
    version INTEGER NOT NULL,
    record TEXT NOT NULL CHECK (length(CAST(record AS BLOB)) <= 1048576),
    digest TEXT NOT NULL
) STRICT;

CREATE TABLE history (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT NOT NULL UNIQUE REFERENCES runs(id),
    started INTEGER NOT NULL,
    title TEXT NOT NULL,
    trials INTEGER NOT NULL CHECK (trials > 0)
) STRICT;
CREATE INDEX history_newest ON history(started DESC, number DESC);

CREATE TABLE measurements (
    run_id TEXT NOT NULL REFERENCES runs(id),
    ordinal INTEGER NOT NULL,
    record TEXT NOT NULL CHECK (length(CAST(record AS BLOB)) <= 1048576),
    digest TEXT NOT NULL,
    PRIMARY KEY (run_id,ordinal)
) STRICT;

CREATE TABLE evidence (
    run_id TEXT NOT NULL REFERENCES runs(id),
    ordinal INTEGER NOT NULL,
    record TEXT NOT NULL CHECK (length(CAST(record AS BLOB)) <= 1048576),
    digest TEXT NOT NULL,
    PRIMARY KEY (run_id,ordinal)
) STRICT;
