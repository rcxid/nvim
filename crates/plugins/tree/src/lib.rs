//! Project file tree sidebar plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::{TreeNode, build_tree};

pub use config::{PLUGIN_ID, keys, plugin_spec};
pub use ui::TreePlugin;
