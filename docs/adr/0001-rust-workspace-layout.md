# ADR 0001: Rust workspace layout

- Status: Accepted
- Date: 2026-11-28

## Context

Mesh is a local-first macOS application that runs coding agents (Codex, Claude Code, and Grok Build) as collaborating teams. The UI, the orchestrator, provider adapters, policy, and durable history need a boundary that can start inside one process and later move the orchestrator into a daemon without rewriting the messages.

An actor runtime would add a second concurrency model on top of the async work those providers already require. A bespoke database would add a query surface the event history does not need yet.

## Decision

Mesh is a Cargo workspace (resolver 2, edition 2021) with these crates:

- `mesh-core`: domain types and identifiers.
- `mesh-protocol`: typed messages between the engine and the UI.
- `mesh-policy`: approvals, budgets, hop limits, and TTL.
- `mesh-provider`: the agent provider trait and its adapters. The Codex app-server and the Claude Code CLI are the first adapters. Grok ACP follows the same trait.
- `mesh-store`: the SQLite event store.
- `mesh-workspace`: the git worktree manager. A task is checked out on a branch named `mesh/<task-id>`.
- `mesh-engine`: in-process orchestration.
- `mesh-desktop` (`apps/desktop`): the macOS application binary. GPUI is a later dependency and is not part of this decision.

The engine runs in-process, behind the typed protocol in `mesh-protocol`. A daemon can come later on that same protocol. The UI does not link the engine's internals.

Orchestration uses plain Tokio. Mesh does not adopt an actor runtime.

Durable history is a SQLite event store owned by `mesh-store`.

## Consequences

- Crate boundaries are the review boundary. Protocol changes are explicit, and provider-specific code stays in `mesh-provider`.
- The first shipping process is the desktop binary. Splitting a daemon out later is a deployment change, not a new message schema.
- Tokio is the only async runtime to account for in cancellation, timeouts, and tests.
- SQLite keeps event history in one local file, with a single writer on the machine running Mesh.
- Worktree branches use the same `mesh/<task-id>` names as contributor task branches.
