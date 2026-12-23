//! Configurable native buffer tabline plugin with centered hover close buttons.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::Plugin;

pub struct TablinePlugin;

impl Plugin for TablinePlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }
}
