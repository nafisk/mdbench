-- Original results stay in trial_grades. A derived set has one policy
-- and exactly one frozen source for each trial. Empty slots are explicit.
CREATE TABLE grade_sets (
    id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id),
    policy TEXT NOT NULL,
    plan TEXT NOT NULL REFERENCES review_plans(id),
    UNIQUE(run_id,policy)
) STRICT;
CREATE TABLE grade_slots (
    grade_set TEXT NOT NULL REFERENCES grade_sets(id),
    trial TEXT NOT NULL REFERENCES trial_bindings(trial),
    job TEXT NOT NULL REFERENCES trial_outputs(job),
    evidence TEXT NOT NULL,
    PRIMARY KEY(grade_set,trial),
    UNIQUE(grade_set,job)
) STRICT;
CREATE TABLE revised_grades (
    grade_set TEXT NOT NULL,
    job TEXT NOT NULL,
    judge TEXT UNIQUE REFERENCES judgments(job),
    result TEXT NOT NULL,
    digest TEXT NOT NULL,
    PRIMARY KEY(grade_set,job),
    FOREIGN KEY(grade_set,job) REFERENCES grade_slots(grade_set,job)
) STRICT;
CREATE TRIGGER immutable_revised_grade BEFORE UPDATE ON revised_grades
BEGIN SELECT RAISE(ABORT,'immutable grade'); END;
CREATE TRIGGER retain_revised_grade BEFORE DELETE ON revised_grades
BEGIN SELECT RAISE(ABORT,'immutable grade'); END;
