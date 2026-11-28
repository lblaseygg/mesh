//! Normalized events a provider adapter yields to the engine.
//!
//! Codex wire names stay inside the adapter. The engine matches on this enum.

use std::fmt;

/// Identity Mesh sends in `initialize.params.clientInfo`.
///
/// `version` tracks this crate. The synthetic tape records `0.1.0`; a version
/// bump has to update that fixture.
pub const CLIENT_NAME: &str = "mesh";
pub const CLIENT_TITLE: &str = "Mesh";

/// What `initialize` told us, minus anything that points at local credentials.
///
/// `codexHome` is dropped on purpose. That directory holds the CLI's auth
/// state, and Mesh does not read or store it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitializeReport {
    pub user_agent: String,
    pub platform_family: String,
    pub platform_os: String,
}

/// JSON-RPC id. Codex uses integers; the schema also allows strings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RpcId {
    Number(i64),
    String(String),
}

impl fmt::Display for RpcId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(value) => write!(f, "{value}"),
            Self::String(value) => f.write_str(value),
        }
    }
}

/// Engine-level answer to one approval request.
///
/// On the Codex wire, [`Self::Approve`] is `accept` and [`Self::Deny`] is
/// `decline`. `decline` rejects the action and lets the turn continue.
/// `cancel`, which also interrupts the turn, is not this spike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    Approve,
    Deny,
}

impl ApprovalDecision {
    pub const fn wire_value(self) -> &'static str {
        match self {
            Self::Approve => "accept",
            Self::Deny => "decline",
        }
    }
}

/// Which Codex approval method produced [`ProviderEvent::ApprovalRequested`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalKind {
    Command,
    FileChange,
}

/// How a turn ended, from `turn/completed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnOutcome {
    Completed,
    Interrupted,
    Failed,
}

/// One normalized fact from a provider session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderEvent {
    ThreadStarted {
        thread_id: String,
    },
    TurnStarted {
        thread_id: String,
        turn_id: String,
    },
    ItemStarted {
        thread_id: String,
        turn_id: String,
        item_id: String,
        item_type: String,
    },
    AgentTextDelta {
        thread_id: String,
        turn_id: String,
        item_id: String,
        delta: String,
    },
    ApprovalRequested {
        request_id: RpcId,
        kind: ApprovalKind,
        thread_id: String,
        turn_id: String,
        item_id: String,
        command: Option<String>,
        reason: Option<String>,
    },
    ServerRequestResolved {
        thread_id: String,
        request_id: RpcId,
    },
    ItemCompleted {
        thread_id: String,
        turn_id: String,
        item_id: String,
        item_type: String,
        status: Option<String>,
    },
    TurnFinished {
        thread_id: String,
        turn_id: String,
        status: TurnOutcome,
    },
    /// A notification this spike does not model. Parsing it must not fail the session.
    UnknownNotification {
        method: String,
    },
}
