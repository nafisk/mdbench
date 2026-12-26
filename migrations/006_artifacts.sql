CREATE TABLE artifacts (
    id TEXT PRIMARY KEY NOT NULL,
    header TEXT NOT NULL CHECK(length(CAST(header AS BLOB)) <= 1048576),
    body TEXT CHECK(length(CAST(body AS BLOB)) <= 1048576)
) STRICT;
