//! Zero-subprocess macOS input source switcher plugin for `nvim_core`.

pub mod config;
pub mod macos;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{CommandSpec, Plugin};

pub struct ImPlugin;

impl Plugin for ImPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreImToggle",
                "Toggle automatic English input source switching",
                |lua, _| ui::cmd_toggle(lua),
            ),
            CommandSpec::simple(
                "NvimCoreImSwitchDefault",
                "Switch immediately to the default English input source",
                |lua, _| ui::cmd_switch_default(lua),
            ),
            CommandSpec::simple(
                "NvimCoreImCurrent",
                "Show current and detected default input source IDs",
                |lua, _| ui::cmd_current(lua),
            ),
        ]
    }

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }
}
