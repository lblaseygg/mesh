//! SQLite event store for Mesh.
//!
//! `mesh-store` is the durable history of a task: an append-only log in a local
//! SQLite file. Callers append [`mesh_core::Event`] values and read
//! [`mesh_core::RecordedEvent`] values back. A duplicate event key is an
//! idempotent no-op. Snapshots store a folded view of a stream.
//!
//! The database uses WAL and `synchronous=FULL`. See
//! `docs/adr/0004-sqlite-event-store.md`.

mod error;
mod schema;
mod store;

pub use error::Error;
pub use store::{EventStore, Snapshot};

#[cfg(test)]
mod tests;

#[cfg(all(test, unix))]
mod crash_test;
