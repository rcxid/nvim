//! Lightweight inline hex color preview plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct ColorPlugin;

impl Plugin for ColorPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::TOGGLE.key, ui::cmd_toggle),
            ActionSpec::new(keys::CYCLE_MODE.key, |lua| ui::cmd_mode(lua, None)),
            ActionSpec::new(keys::CONVERT.key, |lua| ui::cmd_convert(lua, None)),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreColorToggle",
                "Toggle inline hex color previews",
                |lua, _| ui::cmd_toggle(lua),
            ),
            CommandSpec::with_optional_arg(
                "NvimCoreColorMode",
                "Set or cycle color preview mode (virtual|background|foreground)",
                |lua, opts| {
                    let arg: Option<String> = opts.get("args").ok();
                    ui::cmd_mode(lua, arg)
                },
            ),
            CommandSpec::with_optional_arg(
                "NvimCoreColorConvert",
                "Convert color literal under cursor (hex|rgb|hsl)",
                |lua, opts| {
                    let arg: Option<String> = opts.get("args").ok();
                    ui::cmd_convert(lua, arg)
                },
            ),
        ]
    }

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        let tbl = lua.create_table()?;
        tbl.set(
            "setup",
            lua.create_function(|lua, ()| ui::setup_inner(lua))?,
        )?;
        tbl.set(
            "refresh",
            lua.create_function(|lua, ()| ui::refresh_all(lua))?,
        )?;
        tbl.set(
            "toggle",
            lua.create_function(|lua, ()| ui::cmd_toggle(lua))?,
        )?;
        Ok(tbl)
    }
}
