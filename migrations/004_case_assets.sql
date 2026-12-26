CREATE TABLE case_assets (
    revision TEXT NOT NULL,
    upstream TEXT NOT NULL,
    path TEXT NOT NULL,
    PRIMARY KEY (revision,upstream,path),
    FOREIGN KEY (revision,upstream) REFERENCES pack_members(revision,upstream),
    FOREIGN KEY (revision,path) REFERENCES pack_files(revision,path)
) STRICT;

CREATE TRIGGER check_cache_policy BEFORE INSERT ON pack_files
WHEN (SELECT cacheable FROM pack_revisions WHERE revision=NEW.revision) != (NEW.body IS NOT NULL)
BEGIN SELECT RAISE(ABORT,'invalid asset cache policy'); END;
CREATE TRIGGER immutable_asset BEFORE UPDATE ON pack_files
BEGIN SELECT RAISE(ABORT,'immutable asset'); END;
