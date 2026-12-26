CREATE TABLE pack_revisions (
    revision TEXT PRIMARY KEY NOT NULL,
    source TEXT NOT NULL,
    release TEXT NOT NULL,
    track TEXT NOT NULL,
    license TEXT NOT NULL,
    cacheable INTEGER NOT NULL CHECK (cacheable IN (0,1)),
    redistributable INTEGER NOT NULL CHECK (redistributable IN (0,1)),
    manifest TEXT,
    CHECK (cacheable = (manifest IS NOT NULL))
) STRICT;

CREATE TABLE active_packs (
    source TEXT PRIMARY KEY NOT NULL,
    revision TEXT NOT NULL REFERENCES pack_revisions(revision)
) STRICT;

CREATE TABLE pack_files (
    revision TEXT NOT NULL REFERENCES pack_revisions(revision),
    path TEXT NOT NULL,
    digest TEXT NOT NULL,
    size INTEGER NOT NULL CHECK (size >= 0),
    private INTEGER NOT NULL CHECK (private IN (0,1)),
    body TEXT,
    PRIMARY KEY (revision, path)
) STRICT;

CREATE TABLE case_pins (
    digest TEXT PRIMARY KEY NOT NULL,
    source TEXT NOT NULL,
    upstream TEXT NOT NULL,
    parent TEXT REFERENCES case_pins(digest),
    replaces INTEGER NOT NULL CHECK (replaces IN (0,1)),
    changes_digest TEXT
) STRICT;

CREATE TABLE pack_members (
    revision TEXT NOT NULL REFERENCES pack_revisions(revision),
    upstream TEXT NOT NULL,
    digest TEXT NOT NULL REFERENCES case_pins(digest),
    PRIMARY KEY (revision,upstream)
) STRICT;

CREATE TABLE notices (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    digest TEXT NOT NULL REFERENCES case_pins(digest),
    quarantine INTEGER NOT NULL CHECK (quarantine IN (0,1)),
    reason TEXT NOT NULL
) STRICT;
CREATE INDEX affected_cases ON notices(digest);
CREATE TABLE reviewed_fixes (
    successor TEXT NOT NULL REFERENCES case_pins(digest),
    notice INTEGER NOT NULL REFERENCES notices(number),
    review TEXT NOT NULL,
    PRIMARY KEY (successor,notice)
) STRICT;
