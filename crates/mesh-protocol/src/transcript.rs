//! Transcript the engine appends to and the desktop renders.
//!
//! Messages are append-only. A provider stream is a sequence of [`TextChunk`]s
//! on one [`TranscriptMessage`]. This module has no provider and no UI.

use std::fmt;
use std::time::Duration;

/// Messages preloaded by the desktop spike before the live stream starts.
pub const SYNTHETIC_HISTORY_LEN: usize = 5_000;

/// Token rate the desktop spike simulates. Not a provider measurement.
pub const STREAM_TOKENS_PER_SECOND: u64 = 50;

/// Delay between simulated tokens. `1_000 / STREAM_TOKENS_PER_SECOND` milliseconds.
pub const STREAM_TOKEN_INTERVAL: Duration = Duration::from_millis(1_000 / STREAM_TOKENS_PER_SECOND);

/// Words the spike appends, in order, repeating.
const DEMO_TOKENS: &[&str] = &[
    "mesh ",
    "keeps ",
    "the ",
    "transcript ",
    "local ",
    "while ",
    "an ",
    "engine ",
    "streams ",
    "tokens ",
    "into ",
    "one ",
    "assistant ",
    "message ",
];

/// Stable id assigned when a message is pushed. Ids increase from zero.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct MessageId(u64);

impl MessageId {
    pub fn raw(self) -> u64 {
        self.0
    }

    fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

impl fmt::Display for MessageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Who produced a transcript message.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Role {
    User,
    Assistant,
    System,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::System => "system",
        }
    }
}

/// One append-only piece of message text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextChunk {
    text: String,
}

impl TextChunk {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

/// One transcript row: an id, a role, and the chunks appended so far.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptMessage {
    id: MessageId,
    role: Role,
    chunks: Vec<TextChunk>,
    /// Join of `chunks`, kept so readers do not rebuild it.
    text: String,
}

impl TranscriptMessage {
    fn new(id: MessageId, role: Role, text: impl Into<String>) -> Self {
        let text = text.into();
        let chunks = if text.is_empty() {
            Vec::new()
        } else {
            vec![TextChunk::new(text.clone())]
        };
        Self {
            id,
            role,
            chunks,
            text,
        }
    }

    pub fn id(&self) -> MessageId {
        self.id
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn chunks(&self) -> &[TextChunk] {
        &self.chunks
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn text_len(&self) -> usize {
        self.text.len()
    }

    fn append_chunk(&mut self, chunk: TextChunk) {
        self.text.push_str(chunk.text());
        self.chunks.push(chunk);
    }
}

/// In-memory transcript. The desktop spike owns one; the engine will too.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Transcript {
    messages: Vec<TranscriptMessage>,
    next_id: u64,
}

impl Transcript {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.messages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    pub fn messages(&self) -> &[TranscriptMessage] {
        &self.messages
    }

    pub fn get(&self, index: usize) -> Option<&TranscriptMessage> {
        self.messages.get(index)
    }

    pub fn message(&self, id: MessageId) -> Option<&TranscriptMessage> {
        self.messages
            .get(self.index_of(id)?)
            .filter(|message| message.id == id)
    }

    /// Push a message. Empty `text` stores no chunk; later chunks append to it.
    pub fn push_message(&mut self, role: Role, text: impl Into<String>) -> MessageId {
        let id = MessageId::from_raw(self.next_id);
        self.next_id += 1;
        self.messages.push(TranscriptMessage::new(id, role, text));
        id
    }

    /// Append one chunk to an existing message.
    pub fn append_chunk(&mut self, id: MessageId, chunk: TextChunk) -> Result<(), TranscriptError> {
        let Some(index) = self.index_of(id) else {
            return Err(TranscriptError::UnknownMessage(id));
        };
        let Some(message) = self.messages.get_mut(index) else {
            return Err(TranscriptError::UnknownMessage(id));
        };
        if message.id != id {
            return Err(TranscriptError::UnknownMessage(id));
        }
        message.append_chunk(chunk);
        Ok(())
    }

    /// History of `count` messages, alternating user and assistant, with uneven lengths.
    pub fn with_synthetic_history(count: usize) -> Self {
        let mut transcript = Self::new();
        for index in 0..count {
            let role = if index % 2 == 0 {
                Role::User
            } else {
                Role::Assistant
            };
            transcript.push_message(role, synthetic_body(index, role));
        }
        transcript
    }

    fn index_of(&self, id: MessageId) -> Option<usize> {
        let index = usize::try_from(id.0).ok()?;
        (index < self.messages.len()).then_some(index)
    }
}

/// Failures from mutating a [`Transcript`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptError {
    UnknownMessage(MessageId),
}

impl fmt::Display for TranscriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownMessage(id) => write!(f, "unknown transcript message {id}"),
        }
    }
}

impl std::error::Error for TranscriptError {}

/// Next simulated token. The sequence repeats and does not depend on the clock.
pub fn demo_stream_token(step: u64) -> &'static str {
    DEMO_TOKENS[usize::try_from(step % (DEMO_TOKENS.len() as u64)).unwrap_or(0)]
}

fn synthetic_body(index: usize, role: Role) -> String {
    const BODIES: [&str; 4] = [
        "Short note.",
        "A medium message that wraps once the transcript column is a normal window width.",
        "Longer history row, so the virtualized list has to measure uneven heights instead of a single row size. The live stream below this history is a separate message.",
        "One line from the synthetic history.",
    ];
    format!(
        "#{index} {} {}",
        role.as_str(),
        BODIES[index % BODIES.len()]
    )
}

#[cfg(test)]
mod tests {
    use super::{
        demo_stream_token, MessageId, Role, TextChunk, Transcript, TranscriptError,
        STREAM_TOKENS_PER_SECOND, STREAM_TOKEN_INTERVAL, SYNTHETIC_HISTORY_LEN,
    };
    use std::time::Duration;

    #[test]
    fn stream_interval_is_fifty_tokens_per_second() {
        assert_eq!(STREAM_TOKENS_PER_SECOND, 50);
        assert_eq!(STREAM_TOKEN_INTERVAL, Duration::from_millis(20));
        assert_eq!(
            1_000 / STREAM_TOKEN_INTERVAL.as_millis(),
            u128::from(STREAM_TOKENS_PER_SECOND)
        );
    }

    #[test]
    fn push_message_assigns_increasing_ids_and_keeps_role() {
        let mut transcript = Transcript::new();
        let first = transcript.push_message(Role::User, "hello");
        let second = transcript.push_message(Role::System, "policy");
        assert_eq!(first.raw(), 0);
        assert_eq!(second.raw(), 1);
        assert_eq!(transcript.len(), 2);
        assert!(!transcript.is_empty());
        assert_eq!(transcript.get(0).unwrap().role(), Role::User);
        assert_eq!(transcript.get(0).unwrap().text(), "hello");
        assert_eq!(transcript.get(0).unwrap().chunks().len(), 1);
        assert_eq!(transcript.message(second).unwrap().role(), Role::System);
        assert_eq!(
            transcript.message(second).unwrap().role().as_str(),
            "system"
        );
    }

    #[test]
    fn empty_push_has_no_chunks_until_append() {
        let mut transcript = Transcript::new();
        let id = transcript.push_message(Role::Assistant, "");
        let message = transcript.message(id).unwrap();
        assert_eq!(message.chunks().len(), 0);
        assert_eq!(message.text(), "");
        assert_eq!(message.text_len(), 0);
    }

    #[test]
    fn append_chunk_joins_in_order_and_leaves_other_messages() {
        let mut transcript = Transcript::new();
        let earlier = transcript.push_message(Role::User, "keep me");
        let live = transcript.push_message(Role::Assistant, "");
        let mut expected = String::new();
        for step in 0..10 {
            let token = demo_stream_token(step);
            transcript
                .append_chunk(live, TextChunk::new(token))
                .unwrap();
            expected.push_str(token);
        }
        let live_message = transcript.message(live).unwrap();
        assert_eq!(live_message.text(), expected);
        assert_eq!(live_message.text_len(), expected.len());
        assert_eq!(live_message.chunks().len(), 10);
        assert_eq!(live_message.chunks()[0].text(), demo_stream_token(0));
        assert_eq!(live_message.chunks()[9].text(), demo_stream_token(9));
        assert_eq!(transcript.message(earlier).unwrap().text(), "keep me");
        assert_eq!(transcript.message(earlier).unwrap().chunks().len(), 1);
    }

    #[test]
    fn append_chunk_rejects_an_unknown_id() {
        let mut transcript = Transcript::new();
        transcript.push_message(Role::User, "only");
        let missing = MessageId::from_raw(4);
        let error = transcript
            .append_chunk(missing, TextChunk::new("nope"))
            .unwrap_err();
        assert_eq!(error, TranscriptError::UnknownMessage(missing));
        assert_eq!(error.to_string(), "unknown transcript message 4");
    }

    #[test]
    fn demo_stream_token_is_stable_and_repeats() {
        assert_eq!(demo_stream_token(0), demo_stream_token(0));
        assert_ne!(demo_stream_token(0), demo_stream_token(1));
        assert!(!demo_stream_token(0).is_empty());
        let period = 14;
        assert_eq!(demo_stream_token(0), demo_stream_token(period));
        assert_eq!(demo_stream_token(3), demo_stream_token(period + 3));
    }

    #[test]
    fn synthetic_history_is_five_thousand_uneven_messages() {
        let history = Transcript::with_synthetic_history(SYNTHETIC_HISTORY_LEN);
        assert_eq!(history.len(), SYNTHETIC_HISTORY_LEN);
        assert_eq!(history.get(0).unwrap().id().raw(), 0);
        assert_eq!(
            history.get(SYNTHETIC_HISTORY_LEN - 1).unwrap().id().raw(),
            (SYNTHETIC_HISTORY_LEN - 1) as u64
        );
        assert_eq!(history.get(0).unwrap().role(), Role::User);
        assert_eq!(history.get(1).unwrap().role(), Role::Assistant);
        assert_eq!(history.get(2).unwrap().role(), Role::User);
        assert_eq!(history.get(0).unwrap().role().as_str(), "user");
        assert_eq!(history.get(1).unwrap().role().as_str(), "assistant");
        assert_ne!(
            history.get(0).unwrap().text().len(),
            history.get(1).unwrap().text().len()
        );
        assert!(history.get(0).unwrap().text().starts_with("#0 user "));

        let first = history.get(0).unwrap().text().to_string();
        let mut history = history;
        let live = history.push_message(Role::Assistant, "");
        history
            .append_chunk(live, TextChunk::new(demo_stream_token(0)))
            .unwrap();
        assert_eq!(history.get(0).unwrap().text(), first);
        assert_eq!(history.len(), SYNTHETIC_HISTORY_LEN + 1);
        assert_eq!(history.message(live).unwrap().text(), demo_stream_token(0));
    }

    #[test]
    fn role_labels_cover_every_variant() {
        assert_eq!(Role::User.as_str(), "user");
        assert_eq!(Role::Assistant.as_str(), "assistant");
        assert_eq!(Role::System.as_str(), "system");
    }
}
