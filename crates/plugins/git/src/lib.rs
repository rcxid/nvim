//! Lightweight Git status, branch, signcolumn gutter, and hunk navigation plugin for `nvim_core`.

pub mod actions;
pub mod blame;
pub mod config;
pub mod core;
pub mod diff;
pub mod diffview;
pub mod panels;
pub mod panels_core;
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
            ActionSpec::new(keys::PREVIEW_HUNK.key, ui::preview_hunk),
            ActionSpec::new(keys::STAGE_HUNK.key, ui::stage_hunk),
            ActionSpec::new(keys::RESET_HUNK.key, ui::reset_hunk),
            ActionSpec::new(keys::BLAME_LINE.key, ui::blame_popup),
            ActionSpec::new(keys::STATUS_POPUP.key, panels::open_status),
            ActionSpec::new(keys::BRANCHES_POPUP.key, panels::open_branches),
            ActionSpec::new(keys::LOG_POPUP.key, panels::open_log),
            ActionSpec::new(keys::DIFFVIEW.key, diffview::toggle),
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
            CommandSpec::simple(
                "NvimCoreGitPreviewHunk",
                "Preview the git hunk under the cursor",
                |lua, _| ui::preview_hunk(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitStageHunk",
                "Stage the git hunk under the cursor",
                |lua, _| ui::stage_hunk(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitUnstageHunk",
                "Unstage the git hunk under the cursor",
                |lua, _| ui::unstage_hunk(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitResetHunk",
                "Reset the git hunk under the cursor",
                |lua, _| ui::reset_hunk(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitBlame",
                "Show git blame details for the current line",
                |lua, _| ui::blame_popup(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitStatus",
                "Open interactive Git status popup",
                |lua, _| panels::open_status(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitBranches",
                "Open interactive Git branch switcher popup",
                |lua, _| panels::open_branches(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitLog",
                "Open interactive Git commit log popup",
                |lua, _| panels::open_log(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitDiffview",
                "Toggle side-by-side Git diffview tabpage",
                |lua, _| diffview::toggle(lua),
            ),
            CommandSpec::simple(
                "NvimCoreGitDiffviewClose",
                "Close Git diffview tabpage",
                |lua, _| diffview::close(lua),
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
        tbl.set(
            "preview_hunk",
            lua.create_function(|lua, ()| ui::preview_hunk(lua))?,
        )?;
        tbl.set(
            "stage_hunk",
            lua.create_function(|lua, ()| ui::stage_hunk(lua))?,
        )?;
        tbl.set(
            "unstage_hunk",
            lua.create_function(|lua, ()| ui::unstage_hunk(lua))?,
        )?;
        tbl.set(
            "reset_hunk",
            lua.create_function(|lua, ()| ui::reset_hunk(lua))?,
        )?;
        tbl.set(
            "blame",
            lua.create_function(|lua, ()| ui::blame_popup(lua))?,
        )?;
        tbl.set(
            "status_popup",
            lua.create_function(|lua, ()| panels::open_status(lua))?,
        )?;
        tbl.set(
            "branches_popup",
            lua.create_function(|lua, ()| panels::open_branches(lua))?,
        )?;
        tbl.set(
            "log_popup",
            lua.create_function(|lua, ()| panels::open_log(lua))?,
        )?;
        Ok(tbl)
    }
}
