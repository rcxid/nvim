//! Lightweight Git status, branch, signcolumn gutter, and hunk navigation plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod diff;
pub mod ui;

pub use core::{GitStatus, current_branch, parse_head_content, parse_porcelain_z, repo_status};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct GitPlugin;

impl Plugin for GitPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::NEXT_HUNK.key, ui::next_hunk),
            ActionSpec::new(keys::PREV_HUNK.key, ui::prev_hunk),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreGitToggleGutter",
                "Toggle git signcolumn gutter indicators",
                |lua, _| ui::toggle_gutter(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitNextHunk",
                "Jump to the next git hunk",
                |lua, _| ui::next_hunk(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitPrevHunk",
                "Jump to the previous git hunk",
                |lua, _| ui::prev_hunk(lua),
            ),
        ]
    }

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        let tbl = lua.create_table()?;
        tbl.set(
            "status",
            lua.create_function(|lua, root: String| {
                let map = core::repo_status(&root);
                let out = lua.create_table_with_capacity(0, map.len())?;
                for (path, status) in map {
                    out.set(path, status.as_str())?;
                }
                Ok(out)
            })?,
        )?;
        tbl.set(
            "branch",
            lua.create_function(|_, dir: String| Ok(core::current_branch(&dir)))?,
        )?;
        tbl.set(
            "setup",
            lua.create_function(|lua, ()| ui::setup_inner(lua))?,
        )?;
        tbl.set(
            "refresh",
            lua.create_function(|lua, ()| ui::refresh_current(lua))?,
        )?;
        tbl.set(
            "toggle_gutter",
            lua.create_function(|lua, ()| ui::toggle_gutter(lua))?,
        )?;
        tbl.set(
            "next_hunk",
            lua.create_function(|lua, ()| ui::next_hunk(lua))?,
        )?;
        tbl.set(
            "prev_hunk",
            lua.create_function(|lua, ()| ui::prev_hunk(lua))?,
        )?;
        Ok(tbl)
    }
}
