//! Domain types and identifiers for Mesh.
//!
//! `mesh-core` owns the shared vocabulary the rest of the workspace speaks:
//! task ids, agent ids, and the other domain values that the protocol, policy,
//! store, and engine all refer to.
//!
//! Event streams live here too. [`Event`] is what a caller appends. [`RecordedEvent`]
//! is that event plus the global sequence and timestamp the store assigns.
//! `mesh-store` persists them. `mesh-protocol` stays the engine/UI boundary and
//! does not mirror the storage row.

mod event;
mod id;

pub use event::{Event, RecordedEvent};
pub use id::{EmptyId, EventKey, EventType, StreamId};

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_core() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-core");
    }
}
