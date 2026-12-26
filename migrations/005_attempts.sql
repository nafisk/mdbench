CREATE TABLE stage_grants (
    id TEXT PRIMARY KEY NOT NULL,
    plan TEXT NOT NULL REFERENCES review_plans(id),
    principal INTEGER NOT NULL,
    expires INTEGER NOT NULL,
    ceiling INTEGER NOT NULL CHECK (ceiling >= 0),
    execution INTEGER NOT NULL CHECK (execution IN (0,1)),
    judging INTEGER NOT NULL CHECK (judging IN (0,1)),
    revoked INTEGER NOT NULL DEFAULT 0 CHECK (revoked IN (0,1))
) STRICT;

CREATE TABLE run_bindings (
    run_id TEXT PRIMARY KEY NOT NULL,
    plan TEXT NOT NULL REFERENCES review_plans(id),
    condition INTEGER NOT NULL CHECK (condition >= 0)
) STRICT;

CREATE TABLE stage_attempts (
    id TEXT PRIMARY KEY NOT NULL,
    run_id TEXT NOT NULL REFERENCES run_bindings(run_id),
    case_id TEXT NOT NULL,
    repetition INTEGER NOT NULL CHECK (repetition >= 1),
    stage TEXT NOT NULL CHECK(stage IN ('execution','judging')),
    grading_policy TEXT NOT NULL,
    ordinal INTEGER NOT NULL CHECK (ordinal >= 1),
    grant_id TEXT NOT NULL REFERENCES stage_grants(id),
    owner TEXT NOT NULL,
    request_key TEXT NOT NULL UNIQUE,
    reserved_at INTEGER NOT NULL,
    resources TEXT NOT NULL,
    maximum INTEGER NOT NULL CHECK (maximum >= 0),
    charged INTEGER CHECK (charged BETWEEN 0 AND maximum),
    state TEXT NOT NULL CHECK (state IN (
        'reserved','sent','unresolved','completed','retryable','failed','released'
    )),
    CHECK ((state IN ('completed','failed','retryable','released')) = (charged IS NOT NULL)),
    CHECK (state != 'released' OR charged = 0),
    CHECK ((stage = 'execution') = (grading_policy = '')),
    UNIQUE(run_id,case_id,repetition,stage,grading_policy,ordinal)
) STRICT;
CREATE UNIQUE INDEX stage_claim ON stage_attempts(run_id,case_id,repetition,stage,grading_policy)
    WHERE state NOT IN ('released','retryable');
CREATE INDEX grant_attempts ON stage_attempts(grant_id);
CREATE INDEX plan_grants ON stage_grants(plan);
