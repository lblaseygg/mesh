//! Newline-delimited JSON frames.
//!
//! Codex app-server stdio is one JSON value per line. A read can stop in the
//! middle of a line, so bytes sit here until `\n` arrives.

use serde_json::Value;

use crate::error::ProviderError;

/// Byte buffer that yields complete JSON values.
#[derive(Debug, Default)]
pub(crate) struct FrameBuffer {
    pending: Vec<u8>,
}

impl FrameBuffer {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn is_partial(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Append `bytes` and return every value that finished on this push.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Result<Vec<Value>, ProviderError> {
        self.pending.extend_from_slice(bytes);
        let mut frames = Vec::new();
        while let Some(newline) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut line: Vec<u8> = self.pending.drain(..=newline).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            frames.push(decode_line(&line)?);
        }
        Ok(frames)
    }
}

fn decode_line(line: &[u8]) -> Result<Value, ProviderError> {
    serde_json::from_slice(line).map_err(|source| ProviderError::Decode {
        line: preview(line),
        source,
    })
}

fn preview(line: &[u8]) -> String {
    String::from_utf8_lossy(line).chars().take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::FrameBuffer;
    use serde_json::json;

    #[test]
    fn partial_lines_wait_for_newline() {
        let mut buffer = FrameBuffer::new();
        let first = buffer
            .push(br#"{"method":"item/agentMessage/delta","params":{"delta":"Hel"#)
            .expect("partial chunk");
        assert!(first.is_empty());
        assert!(buffer.is_partial());

        let second = buffer
            .push(b"lo\"}}\n{\"method\":\"codex/notARealNotification\",\"params\":{}}\n")
            .expect("rest of the lines");
        assert!(!buffer.is_partial());
        assert_eq!(
            second,
            vec![
                json!({
                    "method": "item/agentMessage/delta",
                    "params": { "delta": "Hello" }
                }),
                json!({
                    "method": "codex/notARealNotification",
                    "params": {}
                }),
            ]
        );
    }

    #[test]
    fn blank_lines_and_crlf_are_skipped() {
        let mut buffer = FrameBuffer::new();
        let frames = buffer
            .push(b"\n{\"id\":1,\"result\":{}}\r\n\n")
            .expect("frames");
        assert_eq!(frames, vec![json!({"id": 1, "result": {}})]);
    }

    #[test]
    fn invalid_json_is_an_error() {
        let mut buffer = FrameBuffer::new();
        let error = buffer.push(b"{not json}\n").expect_err("invalid json");
        let message = error.to_string();
        assert!(message.contains("failed to decode"));
    }
}
