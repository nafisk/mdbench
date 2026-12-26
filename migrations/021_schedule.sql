CREATE TABLE comparison_groups (
    request_id TEXT PRIMARY KEY REFERENCES requests(id),
    seed TEXT NOT NULL,
    algorithm TEXT NOT NULL
) STRICT;

-- Record the actual handoff, including retries, in the transaction that
-- commits delivery. A reservation alone is never counted as dispatch.
CREATE TABLE dispatch_log (
    position INTEGER PRIMARY KEY,
    job TEXT UNIQUE NOT NULL REFERENCES stage_attempts(id),
    trial TEXT NOT NULL REFERENCES trial_bindings(trial)
) STRICT;
CREATE TRIGGER record_dispatch AFTER UPDATE OF state ON stage_attempts
WHEN NEW.stage='execution' AND OLD.state='reserved' AND NEW.state='sent'
BEGIN
    INSERT INTO dispatch_log(job,trial)
        SELECT NEW.id,t.trial FROM trial_bindings t JOIN launch_slots s USING(trial)
        JOIN comparison_groups g USING(request_id)
        WHERE t.run_id=NEW.run_id AND t.case_id=NEW.case_id AND t.repetition=NEW.repetition;
END;
