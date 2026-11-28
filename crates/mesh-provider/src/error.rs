//! Failures from a provider adapter.
//!
//! These are protocol and transport failures. They are not a place to put
//! API keys, OAuth tokens, or other provider credentials.

use std::fmt;

/// Failure while talking to a coding-agent provider.
#[derive(Debug)]
pub enum ProviderError {
    /// The stdio pipe or process failed.
    Io(std::io::Error),
    /// A frame could not be encoded as JSON.
    Encode(serde_json::Error),
    /// A complete line was not valid JSON.
    Decode {
        /// A short prefix of the line, for diagnostics. Not a credential store.
        line: String,
        source: serde_json::Error,
    },
    /// The peer closed the stream before a required response arrived.
    Closed,
    /// The peer returned a JSON-RPC error object.
    Rpc { code: i64, message: String },
    /// A frame or field was not one this adapter can continue from.
    Unexpected { detail: String },
    /// A recorded tape did not match the frame the client sent or expected.
    Tape { detail: String },
    /// A response was missing a field the adapter needs.
    MissingField { context: String, field: String },
    /// The server asked for something this spike does not answer.
    Unsupported { method: String },
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(source) => write!(f, "provider transport error: {source}"),
            Self::Encode(source) => write!(f, "failed to encode a provider frame: {source}"),
            Self::Decode { line, source } => {
                write!(f, "failed to decode a provider frame ({line}): {source}")
            }
            Self::Closed => write!(f, "provider closed the stream"),
            Self::Rpc { code, message } => write!(f, "provider rpc error {code}: {message}"),
            Self::Unexpected { detail } => write!(f, "unexpected provider frame: {detail}"),
            Self::Tape { detail } => write!(f, "provider tape mismatch: {detail}"),
            Self::MissingField { context, field } => {
                write!(f, "provider response {context} is missing {field}")
            }
            Self::Unsupported { method } => {
                write!(f, "provider server request {method} is not handled")
            }
        }
    }
}

impl std::error::Error for ProviderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(source) => Some(source),
            Self::Encode(source) | Self::Decode { source, .. } => Some(source),
            Self::Closed
            | Self::Rpc { .. }
            | Self::Unexpected { .. }
            | Self::Tape { .. }
            | Self::MissingField { .. }
            | Self::Unsupported { .. } => None,
        }
    }
}

impl From<std::io::Error> for ProviderError {
    fn from(source: std::io::Error) -> Self {
        Self::Io(source)
    }
}

impl From<serde_json::Error> for ProviderError {
    fn from(source: serde_json::Error) -> Self {
        Self::Encode(source)
    }
}
