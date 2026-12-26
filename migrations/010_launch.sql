CREATE TABLE requests (
    id TEXT PRIMARY KEY NOT NULL,
    principal INTEGER NOT NULL,
    payload TEXT NOT NULL,
    plan TEXT NOT NULL REFERENCES review_plans(id),
    grant_id TEXT NOT NULL REFERENCES stage_grants(id),
    owner TEXT NOT NULL,
    started INTEGER NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('active','complete','invalid','partial','failed','cancelled')),
    reason TEXT
) STRICT;
CREATE UNIQUE INDEX active_plan ON requests(plan) WHERE status='active';

CREATE TABLE launch_runs (
    run_id TEXT PRIMARY KEY REFERENCES runs(id),
    request_id TEXT NOT NULL REFERENCES requests(id),
    position INTEGER NOT NULL,
    UNIQUE (request_id,position)
) STRICT;

CREATE TABLE launch_slots (
    trial TEXT PRIMARY KEY REFERENCES trial_bindings(trial),
    request_id TEXT NOT NULL REFERENCES requests(id),
    position INTEGER NOT NULL,
    UNIQUE (request_id,position)
) STRICT;
