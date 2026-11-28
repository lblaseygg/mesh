//! Approvals, budgets, hop limits, and TTL for Mesh agent work.
//!
//! `mesh-policy` decides what an agent team is allowed to do: which actions
//! need a person to approve them, how much budget a task may spend, how many
//! hops a collaboration may take, and when an in-flight grant expires.

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_policy() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-policy");
    }
}
