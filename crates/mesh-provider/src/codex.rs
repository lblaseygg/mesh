//! Client for the Codex app-server protocol.
//!
//! Covered here: `initialize`, `thread/start`, `turn/start`, streamed
//! notifications, one approval response, and `turn/interrupt`. Auth methods
//! are not called.

use std::collections::HashSet;
use std::fmt;

use serde_json::Value;

use crate::error::ProviderError;
use crate::event::ApprovalDecision;
use crate::event::InitializeReport;
use crate::event::ProviderEvent;
use crate::event::RpcId;
use crate::message::approval_response;
use crate::message::incoming_event;
use crate::message::initialize_report;
use crate::message::initialize_request;
use crate::message::initialized_notification;
use crate::message::interrupt_request;
use crate::message::parse_incoming;
use crate::message::thread_id_from_result;
use crate::message::thread_start_request;
use crate::message::turn_id_from_result;
use crate::message::turn_start_request;
use crate::message::Incoming;
use crate::provider::Provider;
use crate::transport::CodexTransport;
use crate::transport::StdioTransport;

/// Codex session over any [`CodexTransport`].
pub struct CodexClient<T> {
    transport: T,
    next_id: i64,
    inbox: std::collections::VecDeque<ProviderEvent>,
    pending_approvals: HashSet<RpcId>,
}

impl<T> fmt::Debug for CodexClient<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CodexClient")
            .field("next_id", &self.next_id)
            .field("queued_events", &self.inbox.len())
            .finish_non_exhaustive()
    }
}

impl CodexClient<StdioTransport> {
    /// Spawn `program app-server` and wrap it as a client.
    pub async fn spawn(program: impl AsRef<std::ffi::OsStr>) -> Result<Self, ProviderError> {
        Ok(Self::new(StdioTransport::spawn(program).await?))
    }
}

impl<T: CodexTransport> CodexClient<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            next_id: 1,
            inbox: std::collections::VecDeque::new(),
            pending_approvals: HashSet::new(),
        }
    }

    fn next_id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    async fn roundtrip(&mut self, frame: Value, id: i64) -> Result<Value, ProviderError> {
        self.transport.send(&frame).await?;
        let expected = RpcId::Number(id);
        loop {
            match self.read_item().await? {
                None => return Err(ProviderError::Closed),
                Some(ReadItem::Event(event)) => self.enqueue(event),
                Some(ReadItem::Response { id, result }) if id == expected => return Ok(result),
                Some(ReadItem::Response { id, .. }) => {
                    return Err(ProviderError::Unexpected {
                        detail: format!("response {id} arrived while waiting for {expected}"),
                    });
                }
                Some(ReadItem::RpcError { id, code, message }) if id == expected => {
                    return Err(ProviderError::Rpc { code, message });
                }
                Some(ReadItem::RpcError { id, code, message }) => {
                    return Err(ProviderError::Unexpected {
                        detail: format!(
                            "rpc error {code} for {id} ({message}) while waiting for {expected}"
                        ),
                    });
                }
            }
        }
    }

    fn enqueue(&mut self, event: ProviderEvent) {
        self.note_approval(&event);
        self.inbox.push_back(event);
    }

    fn note_approval(&mut self, event: &ProviderEvent) {
        if let ProviderEvent::ApprovalRequested { request_id, .. } = event {
            self.pending_approvals.insert(request_id.clone());
        }
    }

    async fn read_item(&mut self) -> Result<Option<ReadItem>, ProviderError> {
        let Some(frame) = self.transport.recv().await? else {
            return Ok(None);
        };
        Ok(Some(read_item(parse_incoming(frame)?)?))
    }
}

impl<T: CodexTransport> Provider for CodexClient<T> {
    fn name(&self) -> &'static str {
        "codex"
    }

    async fn initialize(&mut self) -> Result<InitializeReport, ProviderError> {
        let id = self.next_id();
        let result = self.roundtrip(initialize_request(id), id).await?;
        self.transport.send(&initialized_notification()).await?;
        initialize_report(&result)
    }

    async fn start_thread(&mut self, cwd: Option<&str>) -> Result<String, ProviderError> {
        let id = self.next_id();
        let result = self.roundtrip(thread_start_request(id, cwd), id).await?;
        thread_id_from_result(&result)
    }

    async fn start_turn(&mut self, thread_id: &str, text: &str) -> Result<String, ProviderError> {
        let id = self.next_id();
        let result = self
            .roundtrip(turn_start_request(id, thread_id, text), id)
            .await?;
        turn_id_from_result(&result)
    }

    async fn next_event(&mut self) -> Result<Option<ProviderEvent>, ProviderError> {
        if let Some(event) = self.inbox.pop_front() {
            return Ok(Some(event));
        }
        match self.read_item().await? {
            None => Ok(None),
            Some(ReadItem::Event(event)) => {
                self.note_approval(&event);
                Ok(Some(event))
            }
            Some(ReadItem::Response { id, .. }) => Err(ProviderError::Unexpected {
                detail: format!("response {id} arrived with no waiting request"),
            }),
            Some(ReadItem::RpcError { id, code, message }) => Err(ProviderError::Unexpected {
                detail: format!(
                    "rpc error {code} for {id} ({message}) arrived with no waiting request"
                ),
            }),
        }
    }

    async fn resolve_approval(
        &mut self,
        request_id: &RpcId,
        decision: ApprovalDecision,
    ) -> Result<(), ProviderError> {
        if !self.pending_approvals.remove(request_id) {
            return Err(ProviderError::Unexpected {
                detail: format!("no pending approval for request {request_id}"),
            });
        }
        self.transport
            .send(&approval_response(request_id, decision))
            .await
    }

    async fn interrupt(&mut self, thread_id: &str, turn_id: &str) -> Result<(), ProviderError> {
        let id = self.next_id();
        let _result = self
            .roundtrip(interrupt_request(id, thread_id, turn_id), id)
            .await?;
        Ok(())
    }
}

enum ReadItem {
    Event(ProviderEvent),
    Response {
        id: RpcId,
        result: Value,
    },
    RpcError {
        id: RpcId,
        code: i64,
        message: String,
    },
}

#[cfg(feature = "codex-live")]
mod live {
    use super::CodexClient;
    use crate::provider::Provider;

    /// Handshake against a local Codex CLI. Not part of CI.
    ///
    /// ```text
    /// cargo test -p mesh-provider --features codex-live -- --ignored initialize_against_local_codex
    /// ```
    ///
    /// Set `CODEX_BIN` when `codex` is not on `PATH`. Record `codex --version`
    /// in `docs/adr/0003-codex-app-server-adapter.md`.
    #[tokio::test]
    #[ignore = "spawns the installed codex app-server; see examples/codex_live.rs"]
    async fn initialize_against_local_codex() {
        let program = std::env::var("CODEX_BIN").unwrap_or_else(|_| "codex".to_owned());
        let mut client = CodexClient::spawn(program)
            .await
            .expect("spawn codex app-server");
        let report = client.initialize().await.expect("initialize");
        assert!(!report.user_agent.is_empty());
        eprintln!(
            "record this Codex user agent in docs/adr/0003-codex-app-server-adapter.md: {}",
            report.user_agent
        );
    }
}

fn read_item(incoming: Incoming) -> Result<ReadItem, ProviderError> {
    match incoming {
        Incoming::Response { id, result } => Ok(ReadItem::Response { id, result }),
        Incoming::Error { id, code, message } => Ok(ReadItem::RpcError { id, code, message }),
        other => Ok(ReadItem::Event(incoming_event(other)?.ok_or_else(
            || ProviderError::Unexpected {
                detail: "server frame produced neither an event nor a response".to_owned(),
            },
        )?)),
    }
}
