//! Fuzzy file finder and live grep plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::{
    GrepItem, MatchItem, PreviewContent, collect_files, fuzzy_score, grep_files, match_files,
    read_preview, read_preview_with_options,
};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct FinderPlugin;

impl Plugin for FinderPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn dock_items() -> Vec<DockItemSpec> {
        vec![DockItemSpec::action(
            "finder",
            "󰍉",
            "[Find]",
            config::PLUGIN_ID,
            "find_files",
        )]
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::FILES.key, ui::find_files),
            ActionSpec::new(keys::GREP.key, ui::live_grep),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreFinderFiles",
                "Open nvim_core fuzzy file finder",
                |lua, _| ui::find_files(lua),
            ),
            CommandSpec::simple(
                "NvimCoreFinderGrep",
                "Open nvim_core live grep content search",
                |lua, _| ui::live_grep(lua),
            ),
        ]
    }
}
