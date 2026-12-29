//! Strongly-typed Rust colorscheme engine with TOML custom themes for `nvim_core`.

pub mod builtin;
pub mod config;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct ThemePlugin;

impl Plugin for ThemePlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![ActionSpec::new(keys::PICK.key, |lua| {
            ui::cmd_theme(lua, None)
        })]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![CommandSpec::with_optional_arg(
            "NvimCoreTheme",
            "Switch colorscheme (built-in or custom TOML)",
            |lua, opts| {
                let arg: Option<String> = opts.get("args").ok();
                ui::cmd_theme(lua, arg)
            },
        )]
    }

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }
}
