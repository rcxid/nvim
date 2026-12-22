//! Fuzzy file finder and live grep plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::{
    GrepItem, MatchItem, PreviewContent, collect_files, fuzzy_score, grep_files, match_files,
    read_preview, read_preview_with_options,
};

pub use config::{PLUGIN_ID, keys, plugin_spec};
pub use ui::FinderPlugin;
