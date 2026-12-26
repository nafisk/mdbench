CREATE TABLE run_provenance (
    run_id TEXT PRIMARY KEY REFERENCES runs(id),
    schema_version INTEGER NOT NULL CHECK(schema_version>0),
    app_version TEXT NOT NULL,
    skill_available INTEGER NOT NULL CHECK(skill_available IN (0,1)),
    observed_use TEXT NOT NULL CHECK(observed_use IN ('unknown','verified','not_applicable')),
    CHECK((skill_available=0)=(observed_use='not_applicable'))
) STRICT;
