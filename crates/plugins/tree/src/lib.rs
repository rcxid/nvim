//! Project file tree sidebar plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::{TreeNode, build_tree};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct TreePlugin;

impl Plugin for TreePlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn dock_items() -> Vec<DockItemSpec> {
        vec![DockItemSpec::action(
            "tree",
            "󰙅",
            "[Tree]",
            config::PLUGIN_ID,
            "toggle",
        )]
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::TOGGLE.key, ui::toggle),
            ActionSpec::new(keys::REVEAL.key, ui::reveal_current_file),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreTree",
                "Toggle nvim_core project file tree",
                |lua, _| ui::toggle(lua),
            ),
            CommandSpec::simple(
                "NvimCoreTreeReveal",
                "Reveal current file in nvim_core project file tree",
                |lua, _| ui::reveal_current_file(lua),
            ),
        ]
    }
}
