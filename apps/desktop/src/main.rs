//! Placeholder Mesh desktop process.
//!
//! GPUI is intentionally not a dependency yet. This binary prints a version
//! line so the workspace already builds the application crate.

fn main() {
    println!("mesh-desktop {}", env!("CARGO_PKG_VERSION"));
}
