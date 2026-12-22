//! Line-comment toggle plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::{toggle_lines, toggle_lines_with_options};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::Plugin;

pub struct CommentPlugin;

impl Plugin for CommentPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }
}
