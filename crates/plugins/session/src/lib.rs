//! Per-directory session manager plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::session_file_name;

pub use config::{PLUGIN_ID, keys, plugin_spec};
pub use ui::SessionPlugin;
