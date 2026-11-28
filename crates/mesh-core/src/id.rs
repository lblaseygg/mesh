//! Opaque identifiers carried on stored events.

/// Rejected empty identifier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EmptyId {
    kind: &'static str,
}

impl EmptyId {
    /// Which identifier was empty, such as `"stream id"`.
    pub fn kind(self) -> &'static str {
        self.kind
    }
}

impl std::fmt::Display for EmptyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} must be non-empty", self.kind)
    }
}

impl std::error::Error for EmptyId {}

macro_rules! id_newtype {
    ($(#[$meta:meta])* $name:ident, $kind:literal) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Eq, Hash, PartialEq)]
        pub struct $name(String);

        impl $name {
            /// Builds an id from `value`.
            ///
            /// # Errors
            ///
            /// Returns [`EmptyId`] when `value` is empty.
            pub fn new(value: impl Into<String>) -> Result<Self, EmptyId> {
                let value = value.into();
                if value.is_empty() {
                    return Err(EmptyId { kind: $kind });
                }
                Ok(Self(value))
            }

            /// Borrows the id text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

id_newtype!(
    /// Identifier of one event stream.
    ///
    /// A stream is a single ordered history, such as a task or a session. The
    /// value is an opaque non-empty string chosen by the caller.
    StreamId,
    "stream id"
);

id_newtype!(
    /// Idempotency key for one event.
    ///
    /// Keys are unique across the whole store. Appending an event whose key is
    /// already stored does not write a second row.
    EventKey,
    "event key"
);

id_newtype!(
    /// Kind of event, such as `task.created`.
    ///
    /// The store does not interpret the type. Callers use it to decode `payload`.
    EventType,
    "event type"
);

#[cfg(test)]
mod tests {
    use super::{EventKey, EventType, StreamId};

    #[test]
    fn rejects_empty_ids() {
        assert_eq!(StreamId::new("").unwrap_err().kind(), "stream id");
        assert_eq!(EventKey::new("").unwrap_err().kind(), "event key");
        assert_eq!(EventType::new("").unwrap_err().kind(), "event type");
    }

    #[test]
    fn round_trips_text() {
        let stream = StreamId::new("task-1").unwrap();
        assert_eq!(stream.as_str(), "task-1");
        assert_eq!(stream.to_string(), "task-1");
    }
}
