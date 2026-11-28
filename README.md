# Mesh

Mesh is a local-first macOS application that orchestrates coding agents (Codex, Claude Code, and Grok Build) as collaborating teams. The desktop UI will be built with GPUI. This repository is the Rust workspace those teams run on: domain types, a typed engine/UI protocol, policy, provider adapters, a SQLite event store, git worktrees, and an in-process orchestrator.

## Status

Pre-alpha. The workspace layout, licenses, and continuous integration are in place. The crates compile and document their responsibilities. They do not yet orchestrate agents. The desktop binary is a GPUI transcript spike: a virtualized history and one simulated token stream. See [ADR 0002](docs/adr/0002-gpui-transcript-spike.md).

## Workspace layout

| Path | Crate | Responsibility |
| --- | --- | --- |
| `crates/mesh-core` | `mesh-core` | Domain types and identifiers |
| `crates/mesh-protocol` | `mesh-protocol` | Typed messages between the engine and the UI |
| `crates/mesh-policy` | `mesh-policy` | Approvals, budgets, hop limits, and TTL |
| `crates/mesh-provider` | `mesh-provider` | Agent provider trait and adapters (Codex app-server, Claude CLI, Grok ACP later) |
| `crates/mesh-store` | `mesh-store` | SQLite event store |
| `crates/mesh-workspace` | `mesh-workspace` | Git worktree manager. Task branches are named `mesh/<task-id>` |
| `crates/mesh-engine` | `mesh-engine` | In-process orchestration on Tokio |
| `apps/desktop` | `mesh-desktop` | Desktop binary. GPUI transcript spike (virtualized history and a simulated stream) |

`docs/adr/` holds architecture decision records. `fixtures/` and `tapes/` are reserved for captured provider sessions.

[ADR 0001](docs/adr/0001-rust-workspace-layout.md) records why the engine is in-process, why the runtime is plain Tokio, and why history is a SQLite event store.

## Build and test

Stable Rust, rustfmt, and clippy are pinned in `rust-toolchain.toml`.

```bash
cargo build --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
```

`cargo test --workspace` runs the same unit tests when cargo-nextest is not installed. CI on macOS runs fmt, clippy, and nextest. Install nextest from <https://nexte.st/>.

The desktop spike opens a native window (macOS, with Xcode selected). Scroll the history. The last row is a live stream. While it is pinned to the bottom, new tokens keep it there. Scroll up and the view stays put. Frame times are on the window and on stderr (`mesh-desktop frame ...`).

```bash
cargo run -p mesh-desktop
```

## License

Mesh is dual-licensed under your choice of either:

- the MIT License ([LICENSE-MIT](LICENSE-MIT))
- the Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))

Copyright Luis Feliciano.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Mesh by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
