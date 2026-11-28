# ADR 0003: Codex app-server adapter

- Status: Proposed
- Date: 2026-11-28

## Context

Mesh has to drive Codex as one member of a local agent team. Codex documents an app-server protocol for that: JSON-RPC 2.0 messages over stdio, one JSON object per line, with the `"jsonrpc":"2.0"` member omitted on the wire. The CLI the user already installed owns login. Mesh should speak the protocol and should not take custody of provider credentials.

The engine does not exist yet. This spike is the client, a normalized event stream, and a tape the CI can replay.

## Decision

`mesh-provider` owns a `Provider` trait and a `CodexClient` that implements it. The trait is the surface the engine will call later: initialize, start a thread, start a turn, read the next normalized event, answer one approval, and interrupt.

Normalized events stay in `mesh-provider` for this spike. `mesh-protocol` remains the engine/UI boundary from ADR 0001. The engine will map `ProviderEvent` into that protocol when it starts consuming the trait. Provider-specific frames do not move into the UI crate early.

Two transports sit behind the same client:

- `StdioTransport` spawns `<codex> app-server` with `tokio::process`. Arguments are only `app-server`. Stderr is discarded. The child inherits the environment the CLI needs for its own config, and Mesh never reads that environment, `CODEX_HOME`, or auth files. `initialize` results drop `codexHome`.
- `TapeTransport` replays `tapes/codex/stdio-session.jsonl`.

The committed tape is synthetic. It was written from the public schema, not recorded from a live CLI. CI replays it and does not install Codex.

Approval decisions the engine can make in this spike are approve and deny. On the wire those are `accept` and `decline`. `decline` rejects the action and lets the turn continue.

### Protocol surface used

| Call | Direction | Role in this spike |
| --- | --- | --- |
| `initialize` | client request | `clientInfo` name `mesh`, title `Mesh`, version `0.1.0`. No experimental capability opt-in. |
| `initialized` | client notification | Sent with no `params`, matching the generated schema. |
| `thread/start` | client request | Optional `cwd`, `approvalPolicy: "on-request"`, `sandbox: "workspace-write"`. |
| `thread/started` | server notification | Normalized to `ThreadStarted`. |
| `turn/start` | client request | One `{ "type": "text", "text" }` input item. |
| `turn/started` | server notification | Normalized to `TurnStarted`. |
| `item/started`, `item/completed` | server notifications | Item id and type. Completion status when the item has one. |
| `item/agentMessage/delta` | server notification | Normalized to `AgentTextDelta`. |
| `item/commandExecution/requestApproval` | server request | One command approval. File-change approvals parse, and are not in the tape. |
| approval result | client response | `{ "decision": "accept" }` or `"decline"`. |
| `serverRequest/resolved` | server notification | Normalized to `ServerRequestResolved`. |
| `turn/interrupt` | client request | Success result is `{}`. |
| `turn/completed` | server notification | Status `completed`, `interrupted`, or `failed`. |
| anything else | server notification | `UnknownNotification`. It does not fail the read. |

Server requests other than the two approval methods are errors. This spike does not answer auth, elicitation, or dynamic tool calls. In particular it never sends `account/login/start`, `account/read`, or `account/chatgptAuthTokens/refresh`.

### Version matrix

| Surface | Version | Notes |
| --- | --- | --- |
| Codex CLI | unrecorded | Luis: paste `codex --version` here after a live run. |
| App-server schema | public docs as of 2026-11-28 | <https://developers.openai.com/codex/app-server>. Cross-checked against generated v2 types in `openai/codex` (`065e18b0`, 2026-11-28). Not a runtime pin. |
| Tape | `tapes/codex/stdio-session.jsonl` | Synthetic. Marked in the file header. |
| Mesh client | `0.1.0` (`clientInfo.version`) | Bumping the crate version means updating the tape. |

### Where to note a Codex version

Run `codex --version` on the Mac that produced the session. Put that exact line in the Codex CLI row of the table above. The live example prints the same line and points here:

```bash
cargo run -p mesh-provider --example codex_live
```

An ignored test does the handshake only, and only when the feature is on:

```bash
CODEX_BIN="$(which codex)" cargo test -p mesh-provider --features codex-live -- --ignored initialize_against_local_codex
```

### Commercial use of app-server auth

Spec Q11: Codex app-server authentication may not be used commercially. The public app-server docs say app-server authentication has never been permitted for commercial or hosted services, and they point those products at Sign in with ChatGPT.

This adapter does not implement that auth surface. A hosted or commercial Mesh must not grow `account/*` login into this client to satisfy Q11. That would be a different decision.

## Consequences

- CI proves framing, unknown notifications, and the normalized event order without a Codex install.
- A live CLI run is manual, on a machine that already has Codex, and is documented above.
- The engine can depend on `Provider` without learning Codex method names.
- The trait is generic rather than object-safe.

## Open questions

- Does a current `codex app-server` require `"params": {}` on `initialized`? The generated Rust schema omits `params`. The public examples sometimes send an empty object. A live capture should settle it.
- `approvalPolicy` on `thread/start` is marked experimental-nested in the generated schema, while the public examples send `"on-request"`. Confirm the stable server still accepts it.
- Confirm client replies to server requests use `result` (JSON-RPC) rather than the internal `response` field the Rust `ServerResponse` type serializes before conversion.
- Can `thread/started` arrive before the `thread/start` result? The tape follows result, then notification. The client queues notifications that show up early.
- Is engine deny `decline` or `cancel`? This spike uses `decline`. `cancel` also interrupts the turn.
- Should `turn/diff/updated` and command output deltas become their own events, or stay `UnknownNotification` until the engine asks for them?
- Stderr is discarded so Mesh does not retain CLI logs. A redacted capture may still want a short diagnostic channel.
- Which Codex versions stay compatible once Luis records the first real tape? The matrix above is the place to write that down.
