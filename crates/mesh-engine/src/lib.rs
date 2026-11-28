//! In-process orchestration for Mesh, on Tokio.
//!
//! `mesh-engine` runs an agent team inside the desktop process. It drives
//! providers under policy, records events in the store, and exposes that
//! work to the UI only through the typed protocol. A later daemon can host
//! the same engine behind that protocol. The runtime is plain Tokio, not an
//! actor framework.

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_engine() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-engine");
    }
}
