//! Shared types and utilities across `nvim_core` plugin crates.

pub mod settings;

/// Returns the workspace crate version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// A single highlight range within a rendered line (0-based byte offsets).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub col_start: usize,
    pub col_end: usize,
    pub group: String,
}

/// A rendered line paired with optional highlight spans for Lua UI rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderLine {
    pub text: String,
    pub highlights: Vec<HighlightSpan>,
}
