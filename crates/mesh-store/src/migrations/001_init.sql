-- Schema version 1. `PRAGMA user_version` is updated in the same transaction.

CREATE TABLE events (
    seq INTEGER PRIMARY KEY CHECK (seq > 0),
    stream_id TEXT NOT NULL CHECK (length(stream_id) > 0),
    event_key TEXT NOT NULL UNIQUE CHECK (length(event_key) > 0),
    event_type TEXT NOT NULL CHECK (length(event_type) > 0),
    payload TEXT NOT NULL CHECK (json_valid(payload)),
    recorded_at INTEGER NOT NULL
);

CREATE INDEX events_stream_seq ON events (stream_id, seq);

CREATE TRIGGER events_forbid_update
BEFORE UPDATE ON events
BEGIN
    SELECT RAISE(ABORT, 'events are append-only');
END;

CREATE TRIGGER events_forbid_delete
BEFORE DELETE ON events
BEGIN
    SELECT RAISE(ABORT, 'events are append-only');
END;

CREATE TABLE snapshots (
    stream_id TEXT NOT NULL CHECK (length(stream_id) > 0),
    seq INTEGER NOT NULL CHECK (seq > 0),
    payload TEXT NOT NULL CHECK (json_valid(payload)),
    recorded_at INTEGER NOT NULL,
    PRIMARY KEY (stream_id, seq),
    FOREIGN KEY (seq) REFERENCES events (seq)
);
