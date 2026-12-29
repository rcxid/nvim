//! Shared types and utilities across `nvim_core` plugin crates.

pub mod dock;
pub mod render;
pub mod settings;
pub mod theme;

/// Returns the workspace crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
