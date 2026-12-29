//! Lightweight LSP code symbol outline sidebar plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct OutlinePlugin;

impl Plugin for OutlinePlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn dock_items() -> Vec<DockItemSpec> {
        vec![DockItemSpec::action(
            "outline",
            "󰠱",
            "[Outline]",
            config::PLUGIN_ID,
            "toggle",
        )]
    }

    fn actions() -> Vec<ActionSpec> {
        vec![ActionSpec::new(keys::TOGGLE.key, ui::toggle)]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreOutline",
                "Toggle LSP code symbol outline sidebar",
                |lua, _| ui::toggle(lua),
            ),
            CommandSpec::simple(
                "NvimCoreOutlineRefresh",
                "Refresh LSP code symbol outline sidebar",
                |lua, _| ui::refresh_inner(lua),
            ),
        ]
    }

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }
}
