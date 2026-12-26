-- Draft work shares request IDs, owners, grant revocation and the authority
-- marker with evaluation. A draft claim cannot be mistaken for a trial.
CREATE TABLE author_plans (
    id TEXT PRIMARY KEY REFERENCES review_plans(id)
) STRICT;
CREATE TABLE author_inputs (
    draft TEXT NOT NULL,
    name TEXT NOT NULL,
    body TEXT NOT NULL,
    PRIMARY KEY(draft,name)
) STRICT;
CREATE TABLE author_drafts (
    id TEXT PRIMARY KEY,
    original TEXT NOT NULL REFERENCES author_plans(id),
    revision INTEGER NOT NULL CHECK(revision>0),
    updated INTEGER NOT NULL
) STRICT;
CREATE TABLE draft_attempts (
    request_id TEXT PRIMARY KEY REFERENCES requests(id),
    draft TEXT NOT NULL REFERENCES author_drafts(id),
    stage TEXT NOT NULL CHECK(stage IN ('authoring','validation')),
    state TEXT NOT NULL CHECK(state IN ('reserved','sent','completed','released','unresolved')),
    maximum INTEGER NOT NULL CHECK(maximum=0),
    charged INTEGER CHECK(charged=0),
    CHECK((state IN ('completed','released'))=(charged IS NOT NULL))
) STRICT;
CREATE UNIQUE INDEX current_draft_attempt ON draft_attempts(draft)
    WHERE state IN ('reserved','sent','unresolved');
CREATE TABLE author_slots (
    draft TEXT NOT NULL REFERENCES author_drafts(id),
    position INTEGER NOT NULL CHECK(position>0),
    version INTEGER NOT NULL CHECK(version>=0),
    case_id TEXT NOT NULL,
    origin TEXT NOT NULL,
    item TEXT,
    digest TEXT,
    validation TEXT,
    proposal TEXT,
    claim TEXT REFERENCES draft_attempts(request_id),
    PRIMARY KEY(draft,position),
    UNIQUE(draft,case_id),
    CHECK((item IS NULL)=(digest IS NULL)),
    CHECK(validation IS NULL OR digest IS NOT NULL)
) STRICT;
CREATE TABLE author_publications (
    request_id TEXT NOT NULL REFERENCES draft_attempts(request_id),
    position INTEGER NOT NULL,
    version INTEGER NOT NULL,
    digest TEXT NOT NULL,
    PRIMARY KEY(request_id,position)
) STRICT;
CREATE TRIGGER interrupt_draft AFTER UPDATE OF status ON requests
WHEN OLD.status='active' AND NEW.status!='active' BEGIN
  UPDATE draft_attempts SET state='released',charged=0
    WHERE request_id=NEW.id AND state='reserved';
  UPDATE draft_attempts SET state='unresolved'
    WHERE request_id=NEW.id AND state='sent';
  UPDATE author_slots SET claim=NULL WHERE claim=NEW.id AND EXISTS
    (SELECT 1 FROM draft_attempts WHERE request_id=NEW.id AND state='released');
END;
