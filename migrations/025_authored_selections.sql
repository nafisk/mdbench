-- Evaluation previews name the exact reviewed draft. Admission checks that
-- the draft is still current, while a frozen run keeps its own evidence.
CREATE TABLE authored_selections (
    id TEXT PRIMARY KEY,
    draft TEXT NOT NULL REFERENCES author_drafts(id),
    revision INTEGER NOT NULL CHECK(revision>0)
) STRICT;
CREATE TABLE draft_recoveries (
    id TEXT PRIMARY KEY,
    request_id TEXT NOT NULL UNIQUE REFERENCES draft_attempts(request_id)
) STRICT;
