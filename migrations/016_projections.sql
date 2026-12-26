CREATE TABLE verification_summaries (
    source_job TEXT PRIMARY KEY REFERENCES trial_outputs(job),
    summary TEXT NOT NULL REFERENCES artifacts(id)
) STRICT;
CREATE TABLE judge_projections (
    job TEXT PRIMARY KEY REFERENCES judge_inputs(job),
    policy TEXT NOT NULL,
    digest TEXT NOT NULL,
    bytes INTEGER NOT NULL CHECK(bytes>0)
) STRICT;
