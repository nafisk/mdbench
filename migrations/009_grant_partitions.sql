-- Pre-provisioning test grants have no partition and cannot authorize a handoff.
ALTER TABLE stage_grants ADD COLUMN partition TEXT;
UPDATE stage_grants SET revoked=1 WHERE partition IS NULL;
