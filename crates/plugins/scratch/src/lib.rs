//! Persistent scratch file manager plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::{
    ScratchFile, create_file, create_file_with_date, delete_file, list_files, normalize_ext,
    read_preview,
};

pub use config::{PLUGIN_ID, keys, plugin_spec};
pub use ui::ScratchPlugin;
