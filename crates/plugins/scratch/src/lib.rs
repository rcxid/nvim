//! Persistent scratch file manager plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::{
    ScratchFile, create_file, create_file_with_date, delete_file, list_files, normalize_ext,
    preview_daily_name, read_preview,
};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct ScratchPlugin;

impl Plugin for ScratchPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn dock_items() -> Vec<DockItemSpec> {
        vec![DockItemSpec::action(
            "scratch",
            "󱓧",
            "[Scratch]",
            config::PLUGIN_ID,
            "toggle_list",
        )]
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::NEW.key, ui::new_file),
            ActionSpec::new(keys::LIST.key, ui::toggle_list),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreScratchNew",
                "Create a new persistent scratch file",
                |lua, _| ui::new_file(lua),
            ),
            CommandSpec::simple(
                "NvimCoreScratchList",
                "Toggle scratch file list and preview UI",
                |lua, _| ui::toggle_list(lua),
            ),
        ]
    }
}
