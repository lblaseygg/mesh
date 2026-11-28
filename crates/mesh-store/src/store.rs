//! Append-only event log and per-stream snapshots.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use mesh_core::{Event, EventKey, EventType, RecordedEvent, StreamId};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};

use crate::schema::{self, user_version};
use crate::Error;

/// Open SQLite event log.
///
/// One store is one file and one writer. A second connection that tries to
/// write waits for `busy_timeout` and then fails. Readers can reopen the file
/// after the writer exits.
///
/// `append` and `append_batch` commit in a single immediate transaction.
/// `append_batch` of an empty slice commits nothing. If any new event in a
/// batch is rejected, the whole batch rolls back and no sequence number is
/// consumed. An event key that is already stored is a no-op: the call returns
/// that row's sequence and does not change the stored payload, stream, or type.
pub struct EventStore {
    conn: Connection,
    path: PathBuf,
}

/// Folded state of one stream through a global sequence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    /// Stream this snapshot describes.
    pub stream_id: StreamId,
    /// Event sequence this fold includes. That event belongs to `stream_id`.
    pub seq: u64,
    /// JSON value supplied by the caller.
    pub payload: String,
    /// Unix time in milliseconds when this snapshot row was written.
    pub recorded_at_ms: i64,
}

impl EventStore {
    /// Opens or creates the database at `path` and applies pending migrations.
    ///
    /// The parent directory must already exist. Every open turns on WAL,
    /// `synchronous=FULL`, and foreign keys.
    ///
    /// # Errors
    ///
    /// Returns an error when the file cannot be opened, a durability pragma does
    /// not stick, a migration fails, or the file's schema is newer than this build.
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Self, Error> {
        let path = path.as_ref().to_path_buf();
        let mut conn = Connection::open(&path)?;
        schema::configure(&conn)?;
        schema::migrate(&mut conn)?;
        Ok(Self { conn, path })
    }

    /// Schema version stored in `PRAGMA user_version`.
    ///
    /// # Errors
    ///
    /// Returns an error when the pragma cannot be read.
    pub fn schema_version(&self) -> Result<i32, Error> {
        user_version(&self.conn)
    }

    /// Appends one event.
    ///
    /// # Errors
    ///
    /// Returns an error when the payload of a new key is not JSON, or when the
    /// write fails. A duplicate key returns the stored sequence.
    pub fn append(&mut self, event: &Event) -> Result<u64, Error> {
        let seqs = self.append_batch(std::slice::from_ref(event))?;
        match seqs.as_slice() {
            [seq] => Ok(*seq),
            _ => Err(Error::Corrupt { field: "append" }),
        }
    }

    /// Appends `events` in one transaction, in order.
    ///
    /// The returned sequences line up with `events`. Duplicate keys reuse the
    /// stored sequence. Every event in the batch records the same timestamp.
    ///
    /// # Errors
    ///
    /// Returns an error when a new key has a payload that is not one JSON value,
    /// or when the write fails. On error, none of the new events in the batch
    /// are stored.
    pub fn append_batch(&mut self, events: &[Event]) -> Result<Vec<u64>, Error> {
        if events.is_empty() {
            return Ok(Vec::new());
        }
        let recorded_at_ms = now_ms()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let appended = (|| {
            let mut seqs = Vec::with_capacity(events.len());
            for event in events {
                seqs.push(insert_event(&tx, event, recorded_at_ms)?);
            }
            Ok(seqs)
        })();
        commit_tx(tx, appended)
    }

    /// Reads `stream_id` from `from_seq` upward, inclusive, in sequence order.
    ///
    /// `from_seq` of 0 reads the whole stream, because stored sequences start at 1.
    /// Events from other streams are omitted, including when their global sequence
    /// falls inside the range.
    ///
    /// # Errors
    ///
    /// Returns an error when `from_seq` does not fit in a SQLite integer, the
    /// query fails, or a stored row cannot be decoded.
    pub fn read_stream(
        &self,
        stream_id: &StreamId,
        from_seq: u64,
    ) -> Result<Vec<RecordedEvent>, Error> {
        let from_seq = sql_seq(from_seq)?;
        let mut statement = self.conn.prepare(
            "SELECT seq, stream_id, event_key, event_type, payload, recorded_at
             FROM events
             WHERE stream_id = ?1 AND seq >= ?2
             ORDER BY seq ASC",
        )?;
        let mapped =
            statement.query_and_then(params![stream_id.as_str(), from_seq], map_recorded)?;
        let mut events = Vec::new();
        for event in mapped {
            events.push(event?);
        }
        Ok(events)
    }

    /// Returns the snapshot with the highest sequence for `stream_id`.
    ///
    /// # Errors
    ///
    /// Returns an error when the query fails or the row cannot be decoded.
    pub fn load_latest_snapshot(&self, stream_id: &StreamId) -> Result<Option<Snapshot>, Error> {
        let row = self
            .conn
            .query_row(
                "SELECT seq, payload, recorded_at
                 FROM snapshots
                 WHERE stream_id = ?1
                 ORDER BY seq DESC
                 LIMIT 1",
                [stream_id.as_str()],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                    ))
                },
            )
            .optional()?;
        row.map(|(seq, payload, recorded_at_ms)| {
            Ok(Snapshot {
                stream_id: stream_id.clone(),
                seq: parse_seq(seq)?,
                payload,
                recorded_at_ms,
            })
        })
        .transpose()
    }

    /// Writes a snapshot of `stream_id` at `seq`.
    ///
    /// `seq` must already be an event in that stream. Writing the same stream
    /// and sequence again replaces the payload and timestamp. The latest snapshot
    /// is the one with the greatest sequence, not the one written most recently.
    ///
    /// # Errors
    ///
    /// Returns an error when `payload` is not JSON, `seq` is not an event in
    /// `stream_id`, or the write fails.
    pub fn write_snapshot(
        &mut self,
        stream_id: &StreamId,
        seq: u64,
        payload: &str,
    ) -> Result<(), Error> {
        ensure_json(payload)?;
        let seq_sql = sql_seq(seq)?;
        let recorded_at_ms = now_ms()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let written = (|| {
            if !stream_has_event(&tx, stream_id.as_str(), seq_sql)? {
                return Err(Error::MissingEvent {
                    stream_id: stream_id.to_string(),
                    seq,
                });
            }
            tx.execute(
                "INSERT INTO snapshots (stream_id, seq, payload, recorded_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (stream_id, seq) DO UPDATE SET
                    payload = excluded.payload,
                    recorded_at = excluded.recorded_at",
                params![stream_id.as_str(), seq_sql, payload, recorded_at_ms],
            )?;
            Ok(())
        })();
        commit_tx(tx, written)
    }
}

fn commit_tx<T>(tx: Transaction<'_>, result: Result<T, Error>) -> Result<T, Error> {
    match result {
        Ok(value) => Ok(tx.commit().map(|()| value)?),
        Err(err) => {
            tx.rollback()?;
            Err(err)
        }
    }
}

impl std::fmt::Debug for EventStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventStore")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

fn insert_event(tx: &Transaction<'_>, event: &Event, recorded_at_ms: i64) -> Result<u64, Error> {
    if let Some(seq) = existing_seq(tx, event.key.as_str())? {
        return Ok(seq);
    }
    ensure_json(&event.payload)?;
    let seq = next_seq(tx)?;
    tx.execute(
        "INSERT INTO events (
            seq, stream_id, event_key, event_type, payload, recorded_at
         )
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            seq,
            event.stream_id.as_str(),
            event.key.as_str(),
            event.event_type.as_str(),
            event.payload.as_str(),
            recorded_at_ms,
        ],
    )?;
    parse_seq(seq)
}

fn existing_seq(tx: &Transaction<'_>, key: &str) -> Result<Option<u64>, Error> {
    let seq: Option<i64> = tx
        .query_row(
            "SELECT seq FROM events WHERE event_key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()?;
    seq.map(parse_seq).transpose()
}

fn next_seq(tx: &Transaction<'_>) -> Result<i64, Error> {
    let seq: i64 = tx.query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM events", [], |row| {
        row.get(0)
    })?;
    if seq <= 0 {
        return Err(Error::Corrupt { field: "seq" });
    }
    Ok(seq)
}

fn stream_has_event(tx: &Transaction<'_>, stream_id: &str, seq: i64) -> Result<bool, Error> {
    let found: i64 = tx.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM events WHERE seq = ?1 AND stream_id = ?2
         )",
        params![seq, stream_id],
        |row| row.get(0),
    )?;
    Ok(found == 1)
}

fn map_recorded(row: &rusqlite::Row<'_>) -> Result<RecordedEvent, Error> {
    let seq: i64 = row.get(0)?;
    let stream_id: String = row.get(1)?;
    let key: String = row.get(2)?;
    let event_type: String = row.get(3)?;
    let payload: String = row.get(4)?;
    let recorded_at_ms: i64 = row.get(5)?;
    Ok(RecordedEvent {
        seq: parse_seq(seq)?,
        stream_id: StreamId::new(stream_id).map_err(|_| Error::Corrupt { field: "stream_id" })?,
        key: EventKey::new(key).map_err(|_| Error::Corrupt { field: "event_key" })?,
        event_type: EventType::new(event_type).map_err(|_| Error::Corrupt {
            field: "event_type",
        })?,
        payload,
        recorded_at_ms,
    })
}

fn ensure_json(payload: &str) -> Result<(), Error> {
    serde_json::from_str::<serde_json::Value>(payload)
        .map(|_| ())
        .map_err(Error::InvalidPayload)
}

fn now_ms() -> Result<i64, Error> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Clock)?;
    i64::try_from(elapsed.as_millis()).map_err(|_| Error::Clock)
}

fn parse_seq(seq: i64) -> Result<u64, Error> {
    u64::try_from(seq).map_err(|_| Error::Corrupt { field: "seq" })
}

fn sql_seq(seq: u64) -> Result<i64, Error> {
    i64::try_from(seq).map_err(|_| Error::SeqOverflow(seq))
}

#[cfg(test)]
impl EventStore {
    pub(crate) fn journal_mode(&self) -> String {
        self.conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .expect("journal_mode")
    }

    pub(crate) fn synchronous(&self) -> i64 {
        self.conn
            .query_row("PRAGMA synchronous", [], |row| row.get(0))
            .expect("synchronous")
    }

    pub(crate) fn foreign_keys(&self) -> i64 {
        self.conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .expect("foreign_keys")
    }

    pub(crate) fn busy_timeout_ms(&self) -> i64 {
        self.conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .expect("busy_timeout")
    }

    pub(crate) fn execute_sql(&self, sql: &str) -> rusqlite::Result<usize> {
        self.conn.execute(sql, [])
    }

    pub(crate) fn integrity_ok(&self) -> Result<bool, Error> {
        let status: String = self
            .conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        Ok(status == "ok")
    }
}
