//! Configurable Zed-inspired bottom dock (statusline) plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};
use nvim_sdk::plugin::Plugin;

pub struct DockPlugin;

impl Plugin for DockPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn dock_items() -> Vec<DockItemSpec> {
        vec![
            DockItemSpec::info("mode", "", "mode"),
            DockItemSpec::info("branch", "", "branch"),
            DockItemSpec::info("file", "", "file"),
            DockItemSpec::info("diagnostics", "", "diagnostics"),
            DockItemSpec::info("filetype", "", "filetype"),
            DockItemSpec::info("cursor", "", "cursor"),
            DockItemSpec::info("memory", "󰍛", "MEM"),
        ]
    }
}
