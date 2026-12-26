CREATE TABLE drafts (
    id TEXT NOT NULL,
    revision INTEGER NOT NULL CHECK(revision > 0),
    digest TEXT NOT NULL,
    document TEXT NOT NULL,
    PRIMARY KEY (id,revision)
) STRICT;

CREATE TABLE review_plans (
    id TEXT PRIMARY KEY NOT NULL,
    draft_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    document TEXT NOT NULL,
    FOREIGN KEY (draft_id,revision) REFERENCES drafts(id,revision)
) STRICT;

CREATE TABLE reviewed_files (
    plan_id TEXT NOT NULL REFERENCES review_plans(id),
    name TEXT NOT NULL,
    content TEXT NOT NULL CHECK(length(CAST(content AS BLOB)) <= 1048576),
    PRIMARY KEY (plan_id,name)
) STRICT;
