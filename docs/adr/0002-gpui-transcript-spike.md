# ADR 0002: GPUI transcript spike

- Status: Proposed
- Date: 2026-11-28

## Context

Mesh's desktop UI is planned on GPUI (ADR 0001). Before the engine feeds a real transcript, we need to know whether GPUI can hold a long history and a live token stream on screen at 60fps. That question is answered by running a window on a Mac, not by a headless test.

The spike is synthetic. No provider is connected. The transcript types live in `mesh-protocol` so a later engine can append the same chunks the window already renders.

## Decision

`mesh-desktop` depends on Zed's GPUI, pinned to the `gpui-pre` snapshot of one Zed revision. Features are selected per target. The window uses GPUI's variable-height `list`, aligned like a chat log, with tail-follow for the pinned-to-bottom behavior.

`gpui-component` is not a dependency.

### Version pins

| Crate in code | crates.io package | Pin | Zed revision |
| --- | --- | --- | --- |
| `gpui` | `gpui-pre` | `=0.3.14` | `f126950f9d3b62666f97437ae5d4ccac2272c4db` |
| `gpui_platform` | `gpui-pre-platform` | `=0.3.14` | same snapshot |

The `=` requirement is intentional. A caret would let a later `0.3` snapshot change GPUI's API on a lockfile refresh. `Cargo.lock` plus CI's `--locked` checks keep the rest of the graph still. The pin is also in `[workspace.dependencies]` in the root `Cargo.toml`.

`gpui_platform` features:

- macOS: `font-kit`. Metal is always compiled. Without `font-kit`, GPUI lays text out and draws no glyphs.
- Linux and FreeBSD: `wayland` and `x11`, so a local build can open a window. The product target is macOS. CI is `macos-latest` and does not use the Linux features.

### Why this pin

Zed's crate on crates.io is `gpui` `0.2.2`, published 2025-10-22, and it has not moved. That release predates `FollowMode::Tail`, which is the list behavior this spike uses to stay pinned to a growing row and to resume after the reader scrolls back to the bottom.

A git dependency on `zed-industries/zed` pulls the same code through path crates (`sum_tree`, `gpui_macros`, and the rest of that workspace). `gpui-pre` `0.3.14` is the published snapshot of that revision. `gpui-kit` / `gpui-component` `0.11.0` pin the same snapshot, so a later decision to add the component crate does not have to change GPUI first.

### Why not gpui-component

The measurement is GPUI's own `list`: visible rows only, variable height, overdraw of 512px, `ListAlignment::Bottom`, `FollowMode::Tail`. `gpui-component` `0.11.0` adds another virtual list and a large widget set. That would change what the frame times mean and slow the spike's build. It is not useful until this spike is a go and the product needs markdown, code, or input chrome.

### Approach

- `mesh-protocol` owns `MessageId`, `Role`, `TextChunk`, `TranscriptMessage`, and `Transcript`. Chunks append in order. The message keeps the joined text so a reader does not rebuild it.
- The window preloads `SYNTHETIC_HISTORY_LEN` (5,000) messages with uneven lengths, then pushes one empty assistant message.
- A GPUI timer appends `demo_stream_token` every `STREAM_TOKEN_INTERVAL` (20ms, 50 tokens per second). Each append calls `ListState::remeasure_items` on that last row. The item count does not change.
- `FollowMode::Tail` keeps the viewport on the end while the reader is at the bottom. Scrolling up leaves follow mode. Scrolling back to the end resumes it. The header shows `pinned` or `scrolled up`.
- `FrameMeter` records the gap between renders of this view. The header shows last, mean, p95, max, fps, and how many of the last 120 samples exceeded 16.7ms. Every two seconds the process prints a `mesh-desktop frame ...` line.

Frame budget for the checklist: **16.7ms (60fps)**. p95 is the number to compare. A single max above that during a fling is a hitch; a p95 above it is not smooth.

## Consequences

- The desktop binary links GPUI. `cargo run -p mesh-desktop` opens a window instead of printing a version line.
- Protocol tests cover history, chunk append, and the token script. They do not open a window. CI on `macos-latest` compiles the GPUI binary and runs those tests. It does not measure frames.
- macOS needs Xcode (Metal, and the command-line tools selected). GitHub's `macos-latest` image provides that. No extra apt packages were added to CI.
- Our crates still forbid `unsafe`. GPUI uses `unsafe` inside its own crates.

## Open risks

- `gpui-pre` is a snapshot channel, not Zed's crates.io `gpui` crate. The next spike or the product UI has to move the pin on purpose. The API will break across snapshots.
- The live message is unbounded. Every token remeasures one growing row and GPUI shapes the whole string. Frame time can climb with `live_chars` even when history virtualization is fine.
- The list measures rows on demand. A fast fling across 5,000 rows that have not been measured yet can hitch the first time.
- The frame meter samples renders of this view (stream ticks, scrolling, resize). It does not sample a vsync where GPUI presents a cached frame. A hitch that never re-renders the view will not show up. Streaming and scrolling both re-render.
- The executor timer can fire late under load, so the achieved token rate can sit below 50 per second. The overlay's token count is the check.
- Tail-follow and trackpad scrolling need a Mac pass. Linux is only a compile target.
- A go decision here does not choose `gpui-component`, markdown, or input. Those are later.

## Go / no-go checklist

Luis fills this in after `cargo run -p mesh-desktop` on his Mac. Target: smooth 60fps scrolling while the live row is streaming. Budget: p95 frame time at or under **16.7ms**.

- [ ] Window opens. Header reads about 5,000 history messages and one live stream.
- [ ] History rows are uneven and only the visible range is on screen (scroll does not build 5,000 rows up front; the first scroll through a region is the measurement pass).
- [ ] Tokens land on the last row. Overlay token count climbs. Stderr shows `mesh-desktop frame`.
- [ ] Achieved rate is near 50 tokens/s while idle at the bottom (tokens gained over 10 seconds, divided by 10). Recorded: ____ /s.
- [ ] Pinned to the bottom, the viewport stays on the live row as it grows.
- [ ] Scroll up: header switches to `scrolled up`, and the viewport does not jump while tokens append.
- [ ] Scroll back to the end: header returns to `pinned`.
- [ ] Fling through history while streaming. Record overlay or stderr: mean ____ ms, p95 ____ ms, max ____ ms, fps ____.
- [ ] Same numbers after the live row is long (note `live_chars`): mean ____ ms, p95 ____ ms, max ____ ms.
- [ ] p95 while scrolling and streaming is at or under 16.7ms. Yes / no.
- [ ] Decision: **Go** / **No-go**.
- Notes:
