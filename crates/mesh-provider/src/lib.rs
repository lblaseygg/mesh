//! Agent provider trait and adapters for Mesh.
//!
//! `mesh-provider` defines how the engine talks to a coding agent. Adapters
//! for the Codex app-server and the Claude Code CLI live here. A Grok ACP
//! adapter will follow the same trait.

#[cfg(test)]
mod tests {
    #[test]
    fn package_name_is_mesh_provider() {
        let name = env!("CARGO_PKG_NAME");
        assert_eq!(name, "mesh-provider");
    }
}
