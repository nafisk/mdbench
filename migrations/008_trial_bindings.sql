CREATE TABLE trial_bindings (
    trial TEXT PRIMARY KEY NOT NULL,
    run_id TEXT NOT NULL REFERENCES run_bindings(run_id),
    case_id TEXT NOT NULL,
    repetition INTEGER NOT NULL CHECK(repetition > 0),
    UNIQUE(run_id,case_id,repetition)
) STRICT;

INSERT INTO trial_bindings
SELECT DISTINCT o.trial,a.run_id,a.case_id,a.repetition
FROM trial_outputs o JOIN stage_attempts a ON a.id=o.job;
