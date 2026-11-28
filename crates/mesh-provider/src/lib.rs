//! Agent provider trait and adapters for Mesh.
//!
//! `mesh-provider` defines how the engine talks to a coding agent. This crate
//! ships the Codex app-server adapter: JSON-RPC over the user's installed
//! `codex app-server` process, or over a recorded tape in tests. Mesh does not
//! read or store provider credentials. Claude Code and Grok ACP will use the
//! same [`Provider`] trait.
//!
//! Normalized events stay in this crate until the engine maps them into
//! `mesh-protocol` for the UI. See `docs/adr/0003-codex-app-server-adapter.md`.

mod codex;
mod error;
mod event;
mod framing;
mod message;
mod provider;
mod transport;

pub use codex::CodexClient;
pub use error::ProviderError;
pub use event::ApprovalDecision;
pub use event::ApprovalKind;
pub use event::InitializeReport;
pub use event::ProviderEvent;
pub use event::RpcId;
pub use event::TurnOutcome;
pub use event::CLIENT_NAME;
pub use event::CLIENT_TITLE;
pub use provider::Provider;
pub use transport::CodexTransport;
pub use transport::StdioTransport;
pub use transport::TapeTransport;

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_provider() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-provider");
    }
}
