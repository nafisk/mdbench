CREATE TABLE trial_outputs (
    job TEXT PRIMARY KEY REFERENCES stage_attempts(id),
    trial TEXT NOT NULL,
    input_digest TEXT NOT NULL,
    answer TEXT NOT NULL REFERENCES artifacts(id),
    simulated INTEGER NOT NULL CHECK(simulated = 1)
) STRICT;

CREATE TABLE trial_grades (
    job TEXT PRIMARY KEY REFERENCES trial_outputs(job),
    evidence TEXT REFERENCES artifacts(id),
    result TEXT NOT NULL,
    digest TEXT NOT NULL
) STRICT;
