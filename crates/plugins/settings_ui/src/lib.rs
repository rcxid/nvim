//! Schema-driven dual-pane Settings UI plugin for `nvim_core`.

pub mod ui;

use mlua::prelude::*;
use nvim_core_types::dock::DockItemSpec;
use nvim_sdk::plugin::{CommandSpec, Plugin};

pub struct SettingsUiPlugin;

impl Plugin for SettingsUiPlugin {
    const NAME: &'static str = "settings_ui";

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn dock_items() -> Vec<DockItemSpec> {
        vec![DockItemSpec::action(
            "settings",
            "󰒓",
            "[Config]",
            Self::NAME,
            "toggle",
        )]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![CommandSpec::simple(
            "NvimCoreSettings",
            "Open nvim_core Settings UI",
            |lua, _| ui::toggle(lua),
        )]
    }
}
