-- Imported claims have no runnable plan, permissions or answer bindings.
CREATE TABLE report_snapshots (
    number INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL UNIQUE,
    started INTEGER NOT NULL,
    title TEXT NOT NULL,
    trials INTEGER NOT NULL CHECK (trials >= 0),
    simulated INTEGER CHECK (simulated IN (0,1)),
    body TEXT NOT NULL CHECK (length(CAST(body AS BLOB)) <= 1048576),
    digest TEXT NOT NULL
) STRICT;
CREATE VIEW all_history AS
    SELECT number,run_id,started,title,trials,0 AS imported FROM history UNION ALL
    SELECT number,run_id,started,title,trials,1 FROM report_snapshots;
CREATE VIEW next_history_number AS
    SELECT max(coalesce((SELECT max(number) FROM history),0),
               coalesce((SELECT seq FROM sqlite_sequence WHERE name='history'),0),
               coalesce((SELECT max(number) FROM report_snapshots),0)) + 1 AS number;
