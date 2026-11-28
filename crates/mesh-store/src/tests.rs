use mesh_core::{Event, EventKey, EventType, StreamId};

use crate::{Error, EventStore};

fn event(stream: &str, key: &str, payload: &str) -> Event {
    Event {
        stream_id: StreamId::new(stream).expect("stream id"),
        key: EventKey::new(key).expect("event key"),
        event_type: EventType::new("task.noted").expect("event type"),
        payload: payload.to_owned(),
    }
}

fn open_store() -> (tempfile::TempDir, EventStore) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = EventStore::open(dir.path().join("events.db")).expect("open");
    (dir, store)
}

fn assert_millis(recorded_at_ms: i64) {
    assert!(
        recorded_at_ms > 1_000_000_000_000,
        "recorded_at should be unix milliseconds, got {recorded_at_ms}"
    );
}

#[test]
fn package_name_is_mesh_store() {
    let name = env!("CARGO_PKG_NAME");
    assert_eq!(name, "mesh-store");
}

#[test]
fn duplicate_event_key_returns_existing_seq() {
    let (_dir, mut store) = open_store();
    let original = event("stream-a", "key-1", r#"{"n":1}"#);
    let seq = store.append(&original).expect("append");
    let mut replay = original.clone();
    replay.payload = "not-json".to_owned();
    replay.event_type = EventType::new("other").expect("type");
    replay.stream_id = StreamId::new("stream-b").expect("stream");
    assert_eq!(store.append(&replay).expect("duplicate"), seq);

    let mixed = store
        .append_batch(&[replay, event("stream-a", "key-2", r#"{"n":2}"#)])
        .expect("batch");
    assert_eq!(mixed, vec![seq, seq + 1]);

    let stream_a = store.read_stream(&original.stream_id, 0).expect("read a");
    assert_eq!(stream_a.len(), 2);
    assert_eq!(stream_a[0].seq, seq);
    assert_eq!(stream_a[0].payload, r#"{"n":1}"#);
    assert_eq!(stream_a[0].event_type.as_str(), "task.noted");
    assert_eq!(stream_a[0].key.as_str(), "key-1");
    assert_millis(stream_a[0].recorded_at_ms);

    let stream_b = store
        .read_stream(&StreamId::new("stream-b").expect("stream"), 0)
        .expect("read b");
    assert!(stream_b.is_empty());
}

#[test]
fn batch_is_atomic() {
    let (_dir, mut store) = open_store();
    assert!(store.append_batch(&[]).expect("empty").is_empty());

    let first = event("task", "one", r#"{"n":1}"#);
    let first_seq = store.append(&first).expect("first");
    assert_eq!(first_seq, 1);

    let mut invalid = event("task", "three", r#"{"n":3}"#);
    invalid.payload = "not-json".to_owned();
    let err = store
        .append_batch(&[event("task", "two", r#"{"n":2}"#), invalid])
        .expect_err("invalid payload aborts the batch");
    assert!(matches!(err, Error::InvalidPayload(_)), "{err}");

    let stored = store.read_stream(&first.stream_id, 0).expect("read");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].key.as_str(), "one");

    let seqs = store
        .append_batch(&[
            event("task", "two", r#"{"n":2}"#),
            event("task", "three", r#"{"n":3}"#),
            event("task", "four", r#"{"n":4}"#),
        ])
        .expect("batch");
    assert_eq!(seqs, vec![2, 3, 4]);
    let stored = store.read_stream(&first.stream_id, 0).expect("read");
    assert_eq!(
        stored
            .iter()
            .map(|event| (event.seq, event.key.as_str()))
            .collect::<Vec<_>>(),
        vec![(1, "one"), (2, "two"), (3, "three"), (4, "four")]
    );
    assert_eq!(stored[1].recorded_at_ms, stored[2].recorded_at_ms);
    assert_eq!(stored[2].recorded_at_ms, stored[3].recorded_at_ms);
}

#[test]
fn read_stream_is_ordered_from_inclusive_seq() {
    let (_dir, mut store) = open_store();
    let stream_a = StreamId::new("a").expect("stream");
    let stream_b = StreamId::new("b").expect("stream");
    store.append(&event("a", "a1", r#"{"n":1}"#)).expect("a1");
    store.append(&event("b", "b1", r#"{"n":2}"#)).expect("b1");
    store.append(&event("a", "a2", r#"{"n":3}"#)).expect("a2");

    let from_start = store.read_stream(&stream_a, 0).expect("from 0");
    assert_eq!(
        from_start.iter().map(|event| event.seq).collect::<Vec<_>>(),
        vec![1, 3]
    );
    let from_three = store.read_stream(&stream_a, 3).expect("from 3");
    assert_eq!(from_three.len(), 1);
    assert_eq!(from_three[0].key.as_str(), "a2");
    let from_b = store.read_stream(&stream_b, 2).expect("from b");
    assert_eq!(from_b.len(), 1);
    assert_eq!(from_b[0].seq, 2);
    assert!(store.read_stream(&stream_a, 4).expect("tail").is_empty());
}

#[test]
fn snapshots_round_trip_and_latest_is_highest_seq() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("events.db");
    let stream = StreamId::new("task").expect("stream");
    let other = StreamId::new("other").expect("stream");
    let seq_b = {
        let mut store = EventStore::open(&path).expect("open");
        let seq_a = store.append(&event("task", "k1", r#"{"n":1}"#)).expect("a");
        let seq_b = store.append(&event("task", "k2", r#"{"n":2}"#)).expect("b");
        assert!(store.load_latest_snapshot(&stream).expect("none").is_none());

        let err = store
            .write_snapshot(&stream, 99, r#"{"fold":true}"#)
            .expect_err("missing seq");
        assert!(matches!(err, Error::MissingEvent { seq: 99, .. }), "{err}");
        let err = store
            .write_snapshot(&other, seq_a, r#"{"fold":true}"#)
            .expect_err("wrong stream");
        assert!(matches!(err, Error::MissingEvent { .. }), "{err}");
        let err = store
            .write_snapshot(&stream, seq_a, "nope")
            .expect_err("bad json");
        assert!(matches!(err, Error::InvalidPayload(_)), "{err}");

        store
            .write_snapshot(&stream, seq_a, r#"{"fold":1}"#)
            .expect("snap a");
        store
            .write_snapshot(&stream, seq_b, r#"{"fold":2}"#)
            .expect("snap b");
        store
            .write_snapshot(&stream, seq_a, r#"{"fold":1,"revised":true}"#)
            .expect("rewrite a");
        let latest = store
            .load_latest_snapshot(&stream)
            .expect("latest")
            .expect("some");
        assert_eq!(latest.seq, seq_b);
        assert_eq!(latest.payload, r#"{"fold":2}"#);
        assert_eq!(latest.stream_id, stream);
        assert_millis(latest.recorded_at_ms);
        seq_b
    };

    let store = EventStore::open(&path).expect("reopen");
    let latest = store
        .load_latest_snapshot(&stream)
        .expect("latest")
        .expect("some");
    assert_eq!(latest.seq, seq_b);
    assert_eq!(latest.payload, r#"{"fold":2}"#);
}

#[test]
fn reopen_reads_committed_events() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("events.db");
    let stream = StreamId::new("task").expect("stream");
    let seq = {
        let mut store = EventStore::open(&path).expect("open");
        assert_eq!(store.schema_version().expect("version"), 1);
        store
            .append(&event("task", "k", r#"{"ok":true}"#))
            .expect("append")
    };
    let store = EventStore::open(&path).expect("reopen");
    assert_eq!(store.schema_version().expect("version"), 1);
    let stored = store.read_stream(&stream, seq).expect("read");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].payload, r#"{"ok":true}"#);
    assert!(store.integrity_ok().expect("integrity"));
}

#[test]
fn open_sets_wal_full_and_foreign_keys() {
    let (_dir, store) = open_store();
    assert_eq!(store.journal_mode(), "wal");
    assert_eq!(store.synchronous(), 2);
    assert_eq!(store.foreign_keys(), 1);
    assert_eq!(store.busy_timeout_ms(), 5000);
    assert_eq!(store.schema_version().expect("version"), 1);
}

#[test]
fn events_reject_update_and_delete() {
    let (_dir, mut store) = open_store();
    store
        .append(&event("task", "k", r#"{"n":1}"#))
        .expect("append");
    let deleted = store.execute_sql("DELETE FROM events").expect_err("delete");
    assert!(deleted.to_string().contains("append-only"), "{deleted}");
    let updated = store
        .execute_sql("UPDATE events SET event_type = 'rewritten'")
        .expect_err("update");
    assert!(updated.to_string().contains("append-only"), "{updated}");
    let stored = store
        .read_stream(&StreamId::new("task").expect("stream"), 1)
        .expect("read");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].event_type.as_str(), "task.noted");
}

#[test]
fn refuses_newer_schema_version() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("events.db");
    {
        let conn = rusqlite::Connection::open(&path).expect("open");
        conn.pragma_update(None, "user_version", 99)
            .expect("version");
    }
    let err = EventStore::open(&path).expect_err("newer schema");
    assert!(matches!(err, Error::FutureSchema(99)), "{err}");
}
