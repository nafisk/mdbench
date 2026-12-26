-- Keep prior lookups available for inspection. They do not carry the exact
-- patch evidence required by the next policy revision.
CREATE TABLE validation_evidence (
    digest TEXT PRIMARY KEY,
    document TEXT NOT NULL
) STRICT;
UPDATE author_slots SET validation=NULL WHERE validation IS NOT NULL;
