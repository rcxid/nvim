//! Schema-driven dual-pane Settings UI plugin for `nvim_core`.

pub mod ui;

use mlua::prelude::*;
use nvim_core_types::{
    dock::DockItemSpec,
    settings::{PluginSpec, SettingItem, SettingKind, SettingValue},
};
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct SettingsUiPlugin;

impl Plugin for SettingsUiPlugin {
    const NAME: &'static str = "settings_ui";

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(PluginSpec {
            id: Self::NAME.into(),
            name: "Settings".into(),
            settings: vec![SettingItem {
                key: "open".into(),
                label: "Open settings".into(),
                description: "Open nvim_core Settings UI.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>us".into()]),
            }],
        })
    }

    fn actions() -> Vec<ActionSpec> {
        vec![ActionSpec::new("open", ui::toggle)]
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
