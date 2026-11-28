# Mesh

Mesh is a local-first macOS application that orchestrates coding agents (Codex, Claude Code, and Grok Build) as collaborating teams. The desktop UI will be built with GPUI. This repository is the Rust workspace those teams run on: domain types, a typed engine/UI protocol, policy, provider adapters, a SQLite event store, git worktrees, and an in-process orchestrator.

## Status

Pre-alpha. The workspace layout, licenses, and continuous integration are in place. The crates compile and document their responsibilities. They do not yet orchestrate agents, and GPUI is not a dependency yet.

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
| `apps/desktop` | `mesh-desktop` | Desktop binary. Prints a version line until the GPUI shell lands |

`docs/adr/` holds architecture decision records. `fixtures/` and `tapes/` are reserved for captured provider sessions. The Codex tape under `tapes/codex/` is synthetic until a live capture replaces it. [ADR 0003](docs/adr/0003-codex-app-server-adapter.md) covers the app-server adapter.

## Codex app-server

`mesh-provider` can spawn the Codex CLI already installed on the machine (`codex app-server` over stdio). It does not read or store provider credentials. CI replays `tapes/codex/stdio-session.jsonl` and does not run Codex.

On a Mac, print the CLI version and note it in the ADR 0003 version matrix:

```bash
codex --version
cargo run -p mesh-provider --example codex_live
```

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

The desktop placeholder prints its version:

```bash
cargo run -p mesh-desktop
```

## License

Mesh is dual-licensed under your choice of either:

- the MIT License ([LICENSE-MIT](LICENSE-MIT))
- the Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))

Copyright Luis Feliciano.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in Mesh by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
