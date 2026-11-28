# ADR 0004: SQLite event store

- Status: Accepted
- Date: 2026-11-28

## Context

Mesh needs a durable history for agent work. The spec replaces an in-process message bus and a shared blackboard with an append-only event log: the engine appends events, and a restart reads them back. A retried append with the same event key must not create a second event. A batch must not leave a partial write after a process kill.

ADR 0001 puts that log in `mesh-store`, as one local SQLite file with a single writer. This skeleton only needs to open the file, append, read a stream from a sequence, and save or load a snapshot. Full-text search and vector retrieval are later product features, not part of recording the log.

## Decision

`mesh-store` uses rusqlite with the `bundled` SQLite library.

rusqlite is synchronous, which matches one local writer. The engine can call it from a blocking thread when orchestration starts awaiting. The bundled library pins SQLite for the macOS app and for CI, so WAL, JSON, and `user_version` do not depend on whatever SQLite the machine has installed. sqlx brings an async pool and compile-time queries this log does not use. Phase 1 project registration should keep rusqlite unless that work hits a concrete limit. That later task is what closes the SQLx-or-rusqlite question for the whole app.

Event identifiers and the event envelope live in `mesh-core`. `mesh-protocol` stays the engine/UI boundary and does not copy the storage row.

### Schema

Schema version is `PRAGMA user_version`. Migration SQL is embedded in the crate and applied in order. Each migration runs in one transaction that also sets `user_version`. A file written by a newer build is refused.

`events` is append-only. Triggers reject `UPDATE` and `DELETE`.

| Column | Role |
| --- | --- |
| `seq` | Global sequence, `INTEGER PRIMARY KEY`. Assigned as `max(seq) + 1` inside the write transaction, so a rolled-back batch does not leave a gap. The first event is 1. |
| `stream_id` | Stream the event belongs to. Non-empty. |
| `event_key` | Idempotency key. Unique in the whole database, not per stream. |
| `event_type` | Caller-defined type name. Non-empty. The store does not interpret it. |
| `payload` | One JSON value (`json_valid`). |
| `recorded_at` | Unix timestamp in milliseconds. One batch shares one timestamp. |

An index on `(stream_id, seq)` serves stream reads. A duplicate `event_key` is a no-op and returns the stored sequence. The stored payload, stream, and type stay as they were.

`snapshots` holds folded stream state. The primary key is `(stream_id, seq)`. `seq` references `events(seq)`, and the API also requires that event to belong to the same stream. The latest snapshot for a stream is the row with the greatest `seq`. Writing the same stream and sequence again replaces that row.

### Durability

Every open sets:

- `journal_mode=WAL`, which is stored in the file
- `synchronous=FULL` (level 2), which is per connection
- `foreign_keys=ON`, which is per connection
- `busy_timeout=5000`

`synchronous=FULL` returns from a commit only after the WAL frames have been fsynced. In WAL mode, `NORMAL` syncs at checkpoint time and can lose the last committed transactions on power loss. A sequence returned from `append` is history the caller is allowed to treat as committed, so the fsync is the default. A batch is one transaction and pays that cost once.

macOS `fullfsync` (`F_FULLFSYNC`) is left off. `FULL` already fsyncs, which is what makes a returned append survive `SIGKILL`. `fullfsync` also waits for the drive to flush its own cache. That is a separate power-loss control and it dominates latency. It can be turned on later if the threat model requires it.

### Search, later

FTS5 is not in this schema. Replaying a stream is a sequence scan, not a text query. Memory-lite is the feature that needs full-text retrieval, over notes and injected context. An FTS5 table can be added in a later migration once those queries and the tokenizer are known. Adding it now would freeze both before the queries exist.

sqlite-vec is deferred. Semantic retrieval is a stretch-phase evaluation that has to beat FTS5 on a labelled set before Mesh adopts it. sqlite-vec is a loadable extension, and this store uses vanilla bundled SQLite so the app does not ship a custom build. If embeddings win that evaluation, they can be a later migration or a side index. The event log does not need to change shape for that experiment.

## Consequences

- Callers append and read. They do not update or delete events through this API, and the schema triggers reject those statements.
- Sequences are global. One stream's own sequences can have gaps where other streams wrote. The `seq` column itself has no gaps from a rolled-back or killed batch.
- Event keys are unique across the file. Reusing a key on another stream returns the original row.
- One writer. A second writer waits for the busy timeout, then fails, rather than merging sequences.
- FTS5 and sqlite-vec stay out of the process until a later migration has a query to serve.
