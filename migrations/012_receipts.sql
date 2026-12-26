CREATE TABLE attempt_receipts (
    job TEXT PRIMARY KEY REFERENCES stage_attempts(id),
    receipt TEXT NOT NULL UNIQUE,
    digest TEXT NOT NULL,
    disposition TEXT NOT NULL,
    retry_at INTEGER
) STRICT;

CREATE TABLE judge_inputs (
    job TEXT PRIMARY KEY REFERENCES stage_attempts(id),
    source_job TEXT NOT NULL REFERENCES trial_outputs(job),
    answer TEXT NOT NULL REFERENCES artifacts(id)
) STRICT;
