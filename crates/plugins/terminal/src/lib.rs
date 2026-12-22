//! Multi-instance terminal plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod picker;
pub mod ui;

pub use core::{TermInstance, TermManager, TermMode, resolve_shell, shell_label};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};
use nvim_sdk::plugin::Plugin;

pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn dock_items() -> Vec<DockItemSpec> {
        vec![DockItemSpec::action(
            "terminal",
            "",
            "[Term]",
            config::PLUGIN_ID,
            "toggle",
        )]
    }
}
