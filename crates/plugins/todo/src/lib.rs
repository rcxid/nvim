//! Lightweight TODO/FIXME/HACK/NOTE/PERF highlight and list plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct TodoPlugin;

impl Plugin for TodoPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::LIST.key, ui::open_list),
            ActionSpec::new(keys::TOGGLE.key, ui::toggle),
            ActionSpec::new(keys::NEXT.key, ui::next_todo),
            ActionSpec::new(keys::PREV.key, ui::prev_todo),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreTodoList",
                "Open paginated list of workspace TODO comments",
                |lua, _| ui::open_list(lua),
            ),
            CommandSpec::simple(
                "NvimCoreTodoToggle",
                "Toggle TODO comment highlights",
                |lua, _| ui::toggle(lua),
            ),
            CommandSpec::simple(
                "NvimCoreTodoNext",
                "Jump to next TODO comment in buffer",
                |lua, _| ui::next_todo(lua),
            ),
            CommandSpec::simple(
                "NvimCoreTodoPrev",
                "Jump to previous TODO comment in buffer",
                |lua, _| ui::prev_todo(lua),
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
        tbl.set("toggle", lua.create_function(|lua, ()| ui::toggle(lua))?)?;
        tbl.set("list", lua.create_function(|lua, ()| ui::open_list(lua))?)?;
        Ok(tbl)
    }
}
