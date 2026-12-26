CREATE TABLE occupancy (
    request_id TEXT PRIMARY KEY REFERENCES requests(id),
    capacity INTEGER NOT NULL CHECK(capacity > 0),
    peak INTEGER NOT NULL CHECK(peak BETWEEN 0 AND capacity)
) STRICT;
