//! Configurable Zed-inspired bottom dock (statusline) plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::{
    dock::{DockItemKind, DockItemSpec},
    settings::PluginSpec,
};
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

    fn post_register(lua: &Lua) -> LuaResult<()> {
        let items = nvim_sdk::dock::items(lua)?;
        let action_ids: Vec<String> = items
            .iter()
            .filter(|it| it.kind == DockItemKind::Action)
            .map(|it| it.id.to_string())
            .collect();
        let info_ids: Vec<String> = items
            .iter()
            .filter(|it| it.kind == DockItemKind::Info)
            .map(|it| it.id.to_string())
            .collect();
        for key in [keys::LEFT_ITEMS.key, keys::RIGHT_ITEMS.key] {
            nvim_sdk::settings::register_options(lua, Self::NAME, key, action_ids.clone())?;
        }
        for key in [keys::INFO_LEFT_ITEMS.key, keys::INFO_RIGHT_ITEMS.key] {
            nvim_sdk::settings::register_options(lua, Self::NAME, key, info_ids.clone())?;
        }
        Ok(())
    }
}
