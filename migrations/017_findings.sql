CREATE TABLE trial_findings (
    job TEXT PRIMARY KEY REFERENCES trial_outputs(job),
    document TEXT NOT NULL,
    digest TEXT NOT NULL
) STRICT;
CREATE TABLE judgment_limits (
    grant_id TEXT PRIMARY KEY REFERENCES stage_grants(id),
    maximum INTEGER NOT NULL CHECK(maximum>=0)
) STRICT;
CREATE TABLE judgments (
    job TEXT PRIMARY KEY REFERENCES judge_projections(job),
    source_job TEXT NOT NULL REFERENCES trial_findings(job),
    response TEXT NOT NULL,
    digest TEXT NOT NULL
) STRICT;
