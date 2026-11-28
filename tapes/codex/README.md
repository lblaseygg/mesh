# Codex tapes

`stdio-session.jsonl` is a **synthetic** JSONL script, not a capture from `codex app-server`. It was written from the public app-server schema (JSON-RPC 2.0 over stdio, `"jsonrpc"` omitted on the wire) so CI can replay initialize, thread start, turn start, one command approval, an unknown notification, and interrupt without a Codex binary.

Lines beginning with `#` are comments. Each other line is one frame:

```json
{"direction":"client","message":{}}
{"direction":"server","message":{}}
```

`client` is Mesh to Codex. `server` is Codex to Mesh.

## Replace it with a real capture

On a Mac that already has the Codex CLI logged in:

```bash
codex --version
cargo run -p mesh-provider --example codex_live -- --cwd "$PWD" --prompt "Say hello, then run pwd."
```

Paste the `codex --version` line into the version matrix in [`docs/adr/0003-codex-app-server-adapter.md`](../../docs/adr/0003-codex-app-server-adapter.md). That is the place Mesh records which Codex build a tape came from.

Then replace this JSONL with a hand-redacted transcript of the same flow. Keep the `direction` / `message` envelope. Delete tokens, account ids, real home directories, and anything from `~/.codex`. Leave the `# SYNTHETIC` banner out of the replacement, and say which `codex --version` produced it.

Until that capture lands, CI only replays this file. It does not spawn Codex.
