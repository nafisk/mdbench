-- Unverified authoring output has no executable plan, trial or grant.
CREATE TABLE skill_reviews (
    id TEXT PRIMARY KEY,
    body TEXT NOT NULL CHECK (length(CAST(body AS BLOB)) <= 1048576),
    digest TEXT NOT NULL
) STRICT;
