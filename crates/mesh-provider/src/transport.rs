//! How frames move between the client and Codex.
//!
//! [`TapeTransport`] replays a JSONL fixture. [`StdioTransport`] spawns the
//! user's installed `codex app-server`. Neither transport reads provider
//! credentials. The process transport inherits the environment the CLI needs
//! for its own login and discards stderr so Mesh does not keep those logs.

use std::collections::VecDeque;
use std::fmt;
use std::future::Future;
use std::path::Path;
use std::process::Stdio;

use serde_json::Value;
use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWrite;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::process::Child;
use tokio::process::ChildStdin;
use tokio::process::ChildStdout;
use tokio::process::Command;

use crate::error::ProviderError;
use crate::framing::FrameBuffer;

/// Arguments passed to the Codex binary. There is no auth flag in this list.
pub(crate) const APP_SERVER_ARGS: &[&str] = &["app-server"];

/// Byte pipe or child-process stdio that carries JSON frames.
pub trait CodexTransport: Send {
    fn send(&mut self, frame: &Value) -> impl Future<Output = Result<(), ProviderError>> + Send;
    fn recv(&mut self) -> impl Future<Output = Result<Option<Value>, ProviderError>> + Send;
}

/// Async reader/writer pair framed as newline-delimited JSON.
pub(crate) struct IoTransport<R, W> {
    reader: BufReader<R>,
    writer: W,
    frames: FrameBuffer,
    pending: VecDeque<Value>,
}

impl<R, W> IoTransport<R, W>
where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    pub(crate) fn new(reader: R, writer: W) -> Self {
        Self {
            reader: BufReader::new(reader),
            writer,
            frames: FrameBuffer::new(),
            pending: VecDeque::new(),
        }
    }
}

impl<R, W> CodexTransport for IoTransport<R, W>
where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    async fn send(&mut self, frame: &Value) -> Result<(), ProviderError> {
        let mut bytes = serde_json::to_vec(frame)?;
        bytes.push(b'\n');
        self.writer.write_all(&bytes).await?;
        self.writer.flush().await?;
        Ok(())
    }

    async fn recv(&mut self) -> Result<Option<Value>, ProviderError> {
        if let Some(frame) = self.pending.pop_front() {
            return Ok(Some(frame));
        }
        let mut chunk = [0_u8; 8192];
        loop {
            let read = self.reader.read(&mut chunk).await?;
            if read == 0 {
                if self.frames.is_partial() {
                    return Err(ProviderError::Unexpected {
                        detail: "stdio closed in the middle of a JSON line".to_owned(),
                    });
                }
                return Ok(None);
            }
            let frames = self.frames.push(&chunk[..read])?;
            let mut frames = frames.into_iter();
            if let Some(first) = frames.next() {
                self.pending.extend(frames);
                return Ok(Some(first));
            }
        }
    }
}

impl<R, W> fmt::Debug for IoTransport<R, W> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IoTransport")
            .finish_non_exhaustive()
    }
}

/// `codex app-server` on stdio. Drop kills the child.
pub struct StdioTransport {
    child: Child,
    io: IoTransport<ChildStdout, ChildStdin>,
}

impl StdioTransport {
    /// Spawn `program app-server`.
    ///
    /// `program` is the user's Codex binary. Mesh does not pass tokens, does
    /// not read the environment, and points stderr at `null`.
    pub async fn spawn(program: impl AsRef<std::ffi::OsStr>) -> Result<Self, ProviderError> {
        let mut command = Command::new(program);
        command
            .args(APP_SERVER_ARGS)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let mut child = command.spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ProviderError::Unexpected {
                detail: "codex stdin was not piped".to_owned(),
            })?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ProviderError::Unexpected {
                detail: "codex stdout was not piped".to_owned(),
            })?;
        Ok(Self {
            child,
            io: IoTransport::new(stdout, stdin),
        })
    }
}

impl CodexTransport for StdioTransport {
    async fn send(&mut self, frame: &Value) -> Result<(), ProviderError> {
        self.io.send(frame).await
    }

    async fn recv(&mut self) -> Result<Option<Value>, ProviderError> {
        self.io.recv().await
    }
}

impl fmt::Debug for StdioTransport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StdioTransport")
            .field("pid", &self.child.id())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum TapeFrame {
    Client(Value),
    Server(Value),
}

/// Scripted stdio stand-in.
///
/// Each non-comment line is `{"direction":"client"|"server","message":{...}}`.
/// `client` is a frame Mesh sends. `server` is a frame Codex would send.
/// Server frames that sit in front of the next client frame are queued when
/// that client frame is sent, so the caller can pipeline requests.
#[derive(Debug)]
pub struct TapeTransport {
    frames: Vec<TapeFrame>,
    index: usize,
    pending_server: VecDeque<Value>,
}

impl TapeTransport {
    pub fn from_jsonl(text: &str) -> Result<Self, ProviderError> {
        let mut frames = Vec::new();
        for (line_number, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let value: Value =
                serde_json::from_str(trimmed).map_err(|source| ProviderError::Tape {
                    detail: format!("line {} is not JSON: {source}", line_number + 1),
                })?;
            let direction = value
                .get("direction")
                .and_then(Value::as_str)
                .ok_or_else(|| ProviderError::Tape {
                    detail: format!("line {} has no direction", line_number + 1),
                })?;
            let message = value
                .get("message")
                .cloned()
                .ok_or_else(|| ProviderError::Tape {
                    detail: format!("line {} has no message", line_number + 1),
                })?;
            let frame = match direction {
                "client" => TapeFrame::Client(message),
                "server" => TapeFrame::Server(message),
                other => {
                    return Err(ProviderError::Tape {
                        detail: format!("line {} has unknown direction {other}", line_number + 1),
                    });
                }
            };
            frames.push(frame);
        }
        Ok(Self {
            frames,
            index: 0,
            pending_server: VecDeque::new(),
        })
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, ProviderError> {
        let text = std::fs::read_to_string(path.as_ref())?;
        Self::from_jsonl(&text)
    }

    fn pull_pending_servers(&mut self) {
        while let Some(TapeFrame::Server(message)) = self.frames.get(self.index) {
            self.pending_server.push_back(message.clone());
            self.index += 1;
        }
    }
}

impl CodexTransport for TapeTransport {
    async fn send(&mut self, frame: &Value) -> Result<(), ProviderError> {
        self.pull_pending_servers();
        let expected = match self.frames.get(self.index) {
            Some(TapeFrame::Client(message)) => message,
            Some(TapeFrame::Server(_)) => {
                return Err(ProviderError::Tape {
                    detail: "internal tape cursor stopped on a server frame".to_owned(),
                });
            }
            None => {
                return Err(ProviderError::Tape {
                    detail: format!("client sent {} after the tape ended", summarize(frame)),
                });
            }
        };
        if !values_match(expected, frame) {
            return Err(ProviderError::Tape {
                detail: format!(
                    "client frame does not match the tape\nexpected {}\n   sent {}",
                    summarize(expected),
                    summarize(frame)
                ),
            });
        }
        self.index += 1;
        Ok(())
    }

    async fn recv(&mut self) -> Result<Option<Value>, ProviderError> {
        if let Some(frame) = self.pending_server.pop_front() {
            return Ok(Some(frame));
        }
        self.pull_pending_servers();
        if let Some(frame) = self.pending_server.pop_front() {
            return Ok(Some(frame));
        }
        if self.index >= self.frames.len() {
            return Ok(None);
        }
        Err(ProviderError::Tape {
            detail: "tape expects a client frame before another server frame".to_owned(),
        })
    }
}

fn values_match(expected: &Value, actual: &Value) -> bool {
    canonical(expected) == canonical(actual)
}

/// Compare JSON numbers by integer value so a tape's `1` matches an `i64` id.
fn canonical(value: &Value) -> Value {
    match value {
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Value::Number(integer.into())
            } else {
                value.clone()
            }
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        Value::Object(map) => {
            let mut object = serde_json::Map::new();
            for (key, item) in map {
                object.insert(key.clone(), canonical(item));
            }
            Value::Object(object)
        }
        other => other.clone(),
    }
}

fn summarize(value: &Value) -> String {
    let text = canonical(value).to_string();
    text.chars().take(400).collect()
}

#[cfg(test)]
mod tests {
    use super::CodexTransport;
    use super::IoTransport;
    use super::TapeTransport;
    use super::APP_SERVER_ARGS;
    use serde_json::json;
    use tokio::io::duplex;
    use tokio::io::split;
    use tokio::io::AsyncReadExt;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn app_server_args_do_not_carry_credentials() {
        assert_eq!(APP_SERVER_ARGS, ["app-server"]);
    }

    #[test]
    fn tape_numbers_match_i64_ids() {
        let mut tape = TapeTransport::from_jsonl(
            "# SYNTHETIC\n{\"direction\":\"client\",\"message\":{\"id\":1}}\n{\"direction\":\"server\",\"message\":{\"id\":1,\"result\":{}}}\n",
        )
        .expect("tape");
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            tape.send(&json!({"id": 1_i64})).await.expect("send");
            let response = tape.recv().await.expect("recv").expect("frame");
            assert_eq!(response["id"], 1);
        });
    }

    #[tokio::test]
    async fn io_transport_frames_a_split_line() {
        let (client, server) = duplex(1024);
        let (server_read, mut server_write) = split(server);
        let (client_read, client_write) = split(client);
        let echo = tokio::spawn(async move {
            let mut reader = server_read;
            let mut chunk = [0_u8; 8];
            loop {
                let read = reader.read(&mut chunk).await.expect("read");
                if read == 0 {
                    break;
                }
                server_write.write_all(&chunk[..read]).await.expect("write");
                server_write.flush().await.expect("flush");
            }
        });

        let mut transport = IoTransport::new(client_read, client_write);
        transport
            .send(&json!({"method": "ping", "id": 1}))
            .await
            .expect("send");
        let frame = transport.recv().await.expect("recv").expect("frame");
        assert_eq!(frame, json!({"method": "ping", "id": 1}));
        drop(transport);
        echo.await.expect("echo task");
    }
}
