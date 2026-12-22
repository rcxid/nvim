//! Project file tree sidebar plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::{TreeNode, build_tree};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::Plugin;

pub struct TreePlugin;

impl Plugin for TreePlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }
}
