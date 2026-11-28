//! Errors from opening the database and writing or reading events.

/// Failure returned by [`crate::EventStore`].
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// SQLite rejected the operation.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),

    /// A new event or snapshot payload was not one JSON value.
    #[error("payload must be one json value: {0}")]
    InvalidPayload(#[source] serde_json::Error),

    /// `seq` does not name an event in the requested stream.
    #[error("stream {stream_id} has no event at sequence {seq}")]
    MissingEvent {
        /// Stream the snapshot was written for.
        stream_id: String,
        /// Sequence that was not found in that stream.
        seq: u64,
    },

    /// A sequence or cursor does not fit in a SQLite integer.
    #[error("sequence {0} does not fit in a sqlite integer")]
    SeqOverflow(u64),

    /// A stored value could not be turned back into a domain type.
    #[error("stored {field} is invalid")]
    Corrupt {
        /// Column or pragma that failed to decode.
        field: &'static str,
    },

    /// The system clock is unusable for a timestamp.
    #[error("system clock is before the unix epoch or too far in the future")]
    Clock,

    /// `journal_mode` did not stay on WAL after open.
    #[error("sqlite journal_mode is {0}, expected wal")]
    JournalMode(String),

    /// `synchronous` did not stay on FULL after open.
    #[error("sqlite synchronous level is {0}, expected full (2)")]
    Synchronous(i64),

    /// Foreign key enforcement is off, so snapshot links would not be checked.
    #[error("sqlite foreign keys are disabled")]
    ForeignKeysDisabled,

    /// Embedded migration `version` failed. The transaction was rolled back.
    #[error("migration to schema version {version} failed: {source}")]
    Migration {
        /// Target `user_version`.
        version: i32,
        /// SQLite error from the migration statements.
        #[source]
        source: rusqlite::Error,
    },

    /// The file was written by a newer build of Mesh.
    #[error("database schema version {0} is newer than this build supports")]
    FutureSchema(i32),
}

impl Error {
    pub(crate) fn migration(version: i32, source: rusqlite::Error) -> Self {
        Self::Migration { version, source }
    }
}
