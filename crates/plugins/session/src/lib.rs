//! Per-directory session manager plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use core::session_file_name;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{CommandSpec, Plugin};

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreSessionSave",
                "Save current directory session",
                |lua, _| ui::cmd_save(lua),
            ),
            CommandSpec::simple(
                "NvimCoreSessionRestore",
                "Restore current directory session",
                |lua, _| ui::cmd_restore(lua),
            ),
            CommandSpec::simple(
                "NvimCoreSessionDelete",
                "Delete current directory session",
                |lua, _| ui::cmd_delete(lua),
            ),
            CommandSpec::simple(
                "NvimCoreSessionList",
                "List saved sessions and switch in place",
                |lua, _| ui::open_picker(lua),
            ),
        ]
    }
}
