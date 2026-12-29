//! Lightweight vertical indentation guide plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct IndentLinePlugin;

impl Plugin for IndentLinePlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![ActionSpec::new(keys::TOGGLE.key, ui::cmd_toggle)]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![CommandSpec::simple(
            "NvimCoreIndentLineToggle",
            "Toggle vertical indentation guides",
            |lua, _| ui::cmd_toggle(lua),
        )]
    }

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        let tbl = lua.create_table()?;
        tbl.set(
            "setup",
            lua.create_function(|lua, ()| ui::setup_inner(lua))?,
        )?;
        tbl.set(
            "refresh",
            lua.create_function(|lua, ()| ui::refresh_current(lua))?,
        )?;
        tbl.set(
            "toggle",
            lua.create_function(|lua, ()| ui::cmd_toggle(lua))?,
        )?;
        Ok(tbl)
    }
}
