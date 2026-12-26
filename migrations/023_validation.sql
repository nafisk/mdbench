-- Each local observation is claimed and published in one transaction. The
-- batch retains its slot claims across interruption until the owner settles.
CREATE TABLE draft_controls (
    draft TEXT NOT NULL,
    position INTEGER NOT NULL,
    control TEXT NOT NULL CHECK(length(control)>0),
    subject TEXT NOT NULL,
    policy TEXT NOT NULL,
    stage TEXT NOT NULL CHECK(stage='validation'),
    request_id TEXT NOT NULL REFERENCES draft_attempts(request_id),
    expected TEXT NOT NULL CHECK(expected IN ('meets','misses')),
    observed TEXT CHECK(observed IN ('meets','misses','unverified')),
    PRIMARY KEY(draft, position, control, subject, policy, stage),
    FOREIGN KEY(draft, position) REFERENCES author_slots(draft, position)
) STRICT;
