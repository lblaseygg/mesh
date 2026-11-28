//! Git worktree manager for Mesh task branches.
//!
//! `mesh-workspace` checks a task out in its own git worktree on a branch
//! named `mesh/<task-id>`, so agent teams can edit in parallel without
//! sharing a working tree.

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_workspace() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-workspace");
    }
}
