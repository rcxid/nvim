//! Built-in keymap hint popup plugin (`which_key`) for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{CommandSpec, Plugin};

pub struct WhichKeyPlugin;

impl Plugin for WhichKeyPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn commands() -> Vec<CommandSpec> {
        vec![CommandSpec::simple(
            "NvimCoreWhichKey",
            "Show available <leader> keymap hints",
            |lua, _| ui::show_for_leader(lua),
        )]
    }

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        let tbl = lua.create_table()?;
        tbl.set(
            "setup",
            lua.create_function(|lua, ()| ui::setup_inner(lua))?,
        )?;
        tbl.set(
            "show",
            lua.create_function(|lua, ()| ui::show_for_leader(lua))?,
        )?;
        Ok(tbl)
    }
}
