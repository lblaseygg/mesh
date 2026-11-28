//! The provider surface the engine will call.
//!
//! Methods return `impl Future + Send` so the engine can spawn them on Tokio.
//! The trait is still not object-safe. The engine is generic over `P: Provider`
//! until a boxed adapter is worth the allocation.

use std::future::Future;

use crate::error::ProviderError;
use crate::event::ApprovalDecision;
use crate::event::InitializeReport;
use crate::event::ProviderEvent;
use crate::event::RpcId;

/// A coding-agent process Mesh can drive without holding its credentials.
pub trait Provider: Send {
    /// Stable adapter name (`"codex"`, later `"claude"` and `"grok"`).
    fn name(&self) -> &'static str;

    /// Handshake: `initialize`, then the `initialized` notification.
    fn initialize(
        &mut self,
    ) -> impl Future<Output = Result<InitializeReport, ProviderError>> + Send;

    /// Open a thread. `cwd` is an absolute path when the caller has one.
    fn start_thread(
        &mut self,
        cwd: Option<&str>,
    ) -> impl Future<Output = Result<String, ProviderError>> + Send;

    /// Start a user turn whose only input is a text item.
    fn start_turn(
        &mut self,
        thread_id: &str,
        text: &str,
    ) -> impl Future<Output = Result<String, ProviderError>> + Send;

    /// Next normalized event, or `Ok(None)` when the peer closes cleanly.
    fn next_event(
        &mut self,
    ) -> impl Future<Output = Result<Option<ProviderEvent>, ProviderError>> + Send;

    /// Answer one [`ProviderEvent::ApprovalRequested`].
    fn resolve_approval(
        &mut self,
        request_id: &RpcId,
        decision: ApprovalDecision,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;

    /// Cancel an in-flight turn. The turn then finishes as interrupted.
    fn interrupt(
        &mut self,
        thread_id: &str,
        turn_id: &str,
    ) -> impl Future<Output = Result<(), ProviderError>> + Send;
}
