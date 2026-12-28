//! Workspace-aware `Cargo.toml` version hints and navigation plugin for `nvim_core`.

pub mod completion;
pub mod config;
pub mod index;
pub mod ui;
pub mod workspace;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{CommandSpec, Plugin};

pub struct CratesPlugin;

impl Plugin for CratesPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn commands() -> Vec<CommandSpec> {
        vec![CommandSpec::simple(
            "NvimCoreCratesRefresh",
            "Refresh local Cargo index hints for open Cargo.toml buffers",
            |lua, _| ui::refresh_current(lua),
        )]
    }
}
