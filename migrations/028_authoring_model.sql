-- One preference for future drafts. Provider credentials stay outside history.
CREATE TABLE authoring_model (
    id INTEGER PRIMARY KEY CHECK(id = 1),
    choice TEXT NOT NULL CHECK(choice IN ('astra','neon','both','apple','recorded'))
) STRICT;
