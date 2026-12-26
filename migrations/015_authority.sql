-- Pre-marker grants cannot prove that their history has not been rolled back.
UPDATE stage_grants SET revoked=1;
UPDATE stage_attempts SET state='released',charged=0 WHERE state='reserved';
UPDATE stage_attempts SET state='unresolved' WHERE state='sent';
UPDATE requests SET status='partial',reason='History upgraded. Review saved evidence.' WHERE status='active';
CREATE TABLE authority_generation (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    generation TEXT NOT NULL,
    installation TEXT NOT NULL
) STRICT;
INSERT INTO authority_generation VALUES(1,'',lower(hex(randomblob(16))));
CREATE TABLE legacy_owners (owner TEXT PRIMARY KEY REFERENCES coordinators(owner)) STRICT;
INSERT INTO legacy_owners SELECT owner FROM coordinators;
