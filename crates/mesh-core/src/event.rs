//! Events appended to a stream and the records read back.

use crate::{EventKey, EventType, StreamId};

/// Event a caller wants to append.
///
/// `payload` is JSON text. The store rejects a new key whose payload is not one
/// JSON value. A key that is already stored returns the original sequence and
/// leaves the stored payload unchanged.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Event {
    /// Stream this event belongs to.
    pub stream_id: StreamId,
    /// Idempotency key, unique across the store.
    pub key: EventKey,
    /// Caller-defined event kind.
    pub event_type: EventType,
    /// JSON value.
    pub payload: String,
}

/// Event as stored, including the global sequence assigned at commit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordedEvent {
    /// Global sequence. The first committed event is 1. Sequences have no gaps
    /// from rolled-back batches. Other streams share the same counter, so one
    /// stream's sequences are not necessarily contiguous.
    pub seq: u64,
    /// Stream this event belongs to.
    pub stream_id: StreamId,
    /// Idempotency key.
    pub key: EventKey,
    /// Caller-defined event kind.
    pub event_type: EventType,
    /// JSON value stored at append time.
    pub payload: String,
    /// Unix time in milliseconds when the batch committed.
    pub recorded_at_ms: i64,
}
