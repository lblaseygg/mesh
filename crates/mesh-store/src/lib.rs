//! SQLite event store for Mesh.
//!
//! `mesh-store` is the durable history of a task: the append-only events the
//! engine records while a team of agents works. The database is a local
//! SQLite file.

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_store() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-store");
    }
}
