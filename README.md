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

`docs/adr/` holds architecture decision records. `fixtures/` and `tapes/` are reserved for captured provider sessions.

[ADR 0001](docs/adr/0001-rust-workspace-layout.md) records why the engine is in-process, why the runtime is plain Tokio, and why history is a SQLite event store. [ADR 0005](docs/adr/0005-docker.md) records the Linux dev container, the Docker CI job, and the planned per-task Compose `ServiceManager` (not implemented).

## Build and test

Stable Rust, rustfmt, and clippy are pinned in `rust-toolchain.toml`.

```bash
cargo build --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
```

`cargo test --workspace` runs the same unit tests when cargo-nextest is not installed. CI runs fmt, clippy, and nextest on macOS, which is the required gate, and again inside the Linux dev container. Install nextest from <https://nexte.st/>.

## Linux dev container

`.devcontainer/` is an Ubuntu image for headless builds. It reads the Rust channel from `rust-toolchain.toml` and installs cargo-nextest, SQLite, and the Wayland, X11, and Vulkan packages GPUI needs at compile time. The desktop UI does not run in this container: there is no display server, and those packages are link libraries, not a session. `cargo build --workspace --locked` is the supported check.

The image is not a Docker host. Agent-managed Compose services for a target repository are specified in ADR 0005 and are not implemented. CI on `ubuntu-latest` builds this image with a layer cache and runs fmt, clippy, and nextest inside it.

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
