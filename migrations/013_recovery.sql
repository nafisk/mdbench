CREATE TABLE coordinators (
    owner TEXT PRIMARY KEY,
    request_id TEXT NOT NULL UNIQUE REFERENCES requests(id),
    partition TEXT NOT NULL,
    lock_id TEXT NOT NULL,
    heartbeat INTEGER NOT NULL
) STRICT;
CREATE TABLE runtime_handles (
    job TEXT PRIMARY KEY REFERENCES stage_attempts(id),
    owner TEXT NOT NULL REFERENCES coordinators(owner),
    label TEXT NOT NULL UNIQUE,
    client_request TEXT NOT NULL UNIQUE
) STRICT;
CREATE TABLE continuations (
    request_id TEXT PRIMARY KEY REFERENCES requests(id),
    root TEXT NOT NULL REFERENCES requests(id),
    previous TEXT NOT NULL UNIQUE REFERENCES requests(id)
) STRICT;
CREATE VIEW request_runs AS
    SELECT * FROM launch_runs UNION ALL
    SELECT l.run_id,c.request_id,l.position FROM continuations c JOIN launch_runs l ON l.request_id=c.root;
CREATE VIEW current_runs AS
    SELECT * FROM request_runs a WHERE NOT EXISTS(SELECT 1 FROM continuations c WHERE c.previous=a.request_id);
CREATE TABLE grade_recoveries (
    job TEXT NOT NULL REFERENCES trial_outputs(job),
    owner TEXT NOT NULL REFERENCES coordinators(owner),
    started INTEGER NOT NULL,
    PRIMARY KEY(job,owner)
) STRICT;
