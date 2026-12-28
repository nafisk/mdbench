-- Private text checks have no authority to dispatch a pack or run a patch.
CREATE TABLE skill_checks (
    discovery TEXT NOT NULL REFERENCES skill_reviews(id),
    position INTEGER NOT NULL,
    body TEXT NOT NULL,
    digest TEXT NOT NULL,
    PRIMARY KEY (discovery, position)
) STRICT;

CREATE TABLE skill_scores (
    id TEXT PRIMARY KEY,
    discovery TEXT NOT NULL REFERENCES skill_reviews(id),
    body TEXT NOT NULL,
    digest TEXT NOT NULL
) STRICT;
CREATE INDEX skill_scores_by_draft ON skill_scores(discovery);
