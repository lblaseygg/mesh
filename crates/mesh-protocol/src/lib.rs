//! Typed messages between the Mesh engine and the UI.
//!
//! `mesh-protocol` is the boundary the desktop talks to. The engine runs
//! in-process today; a later daemon can speak the same messages without
//! the UI taking a dependency on orchestration internals.

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_protocol() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-protocol");
    }
}
