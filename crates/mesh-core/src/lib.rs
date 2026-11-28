//! Domain types and identifiers for Mesh.
//!
//! `mesh-core` owns the shared vocabulary the rest of the workspace speaks:
//! task ids, agent ids, and the other domain values that the protocol, policy,
//! store, and engine all refer to.

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_core() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-core");
    }
}
