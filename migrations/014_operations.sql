CREATE TABLE closed_requests (
    request_id TEXT PRIMARY KEY REFERENCES requests(id),
    closed_at INTEGER NOT NULL
) STRICT;
CREATE VIEW request_state AS
    SELECT r.id,r.plan,r.principal,r.reason,
           CASE WHEN c.request_id IS NULL THEN r.status ELSE 'closed' END AS status
    FROM requests r LEFT JOIN closed_requests c ON c.request_id=r.id;
CREATE TABLE recovery_plans (
    id TEXT PRIMARY KEY,
    check_only INTEGER NOT NULL CHECK(check_only IN (0,1)),
    document TEXT NOT NULL
) STRICT;
CREATE TABLE reconciliations (
    request_id TEXT PRIMARY KEY REFERENCES requests(id),
    operation TEXT NOT NULL REFERENCES recovery_plans(id),
    document TEXT NOT NULL
) STRICT;
