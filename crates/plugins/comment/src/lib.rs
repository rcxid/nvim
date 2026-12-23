//! Line-comment toggle plugin for `nvim_core`.

pub mod config;
pub mod core;

pub use core::{toggle_lines, toggle_lines_with_options};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::{
    nvim,
    plugin::{ActionSpec, Plugin},
};

fn toggle_range_inner(lua: &Lua, line1: i64, line2: i64) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let bufnr = api.get_current_buf()?;
    let commentstring = api.get_buf_option_str(lua, bufnr, "commentstring")?;
    if commentstring.is_empty() {
        return api.notify_warn("commentstring is empty for current buffer");
    }

    let start_idx = (line1 - 1).max(0);
    let end_idx = line2.max(start_idx);
    let lines = api.buf_get_lines(bufnr, start_idx, end_idx, false)?;
    if lines.is_empty() {
        return Ok(());
    }

    let pad_space = CommentPlugin::settings(lua).get(keys::PAD_SPACE);
    let updated = core::toggle_lines_with_options(&lines, &commentstring, pad_space);
    api.buf_set_lines(bufnr, start_idx, end_idx, false, updated)
}

pub struct CommentPlugin;

fn toggle_line_action(lua: &Lua) -> LuaResult<()> {
    let vim: LuaTable = lua.globals().get("vim")?;
    let fn_tbl: LuaTable = vim.get("fn")?;
    let mode_fn: LuaFunction = fn_tbl.get("mode")?;
    let mode: String = mode_fn.call(())?;
    if matches!(mode.as_str(), "v" | "V" | "\x16") {
        let api_tbl: LuaTable = vim.get("api")?;
        let replace: LuaFunction = api_tbl.get("nvim_replace_termcodes")?;
        let feedkeys: LuaFunction = api_tbl.get("nvim_feedkeys")?;
        let esc: LuaString = replace.call(("<Esc>", true, false, true))?;
        feedkeys.call::<()>((esc, "nx", false))?;
        let api = nvim::api(lua)?;
        let mut start_line = api.buf_get_mark(0, "<")?.row;
        let mut end_line = api.buf_get_mark(0, ">")?.row;
        if start_line > end_line {
            std::mem::swap(&mut start_line, &mut end_line);
        }
        toggle_range_inner(lua, start_line, end_line)
    } else {
        let line = nvim::api(lua)?.win_get_cursor(0)?.row;
        toggle_range_inner(lua, line, line)
    }
}

impl Plugin for CommentPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        let tbl = lua.create_table()?;
        let toggle_lines =
            lua.create_function(|lua, (lines, commentstring): (Vec<String>, String)| {
                let out = core::toggle_lines(&lines, &commentstring);
                lua.create_sequence_from(out)
            })?;
        let toggle_lines_with_options = lua.create_function(
            |lua, (lines, commentstring, pad_space): (Vec<String>, String, bool)| {
                let out = core::toggle_lines_with_options(&lines, &commentstring, pad_space);
                lua.create_sequence_from(out)
            },
        )?;

        tbl.set("toggle_lines", toggle_lines)?;
        tbl.set("toggle_lines_with_options", toggle_lines_with_options)?;
        tbl.set(
            "toggle_range",
            lua.create_function(|lua, (line1, line2): (i64, i64)| {
                toggle_range_inner(lua, line1, line2)
            })?,
        )?;
        tbl.set(
            "toggle_current_line",
            lua.create_function(|lua, ()| {
                let line = nvim::api(lua)?.win_get_cursor(0)?.row;
                toggle_range_inner(lua, line, line)
            })?,
        )?;
        tbl.set(
            "toggle_visual_selection",
            lua.create_function(|lua, ()| {
                let api = nvim::api(lua)?;
                let mut start_line = api.buf_get_mark(0, "<")?.row;
                let mut end_line = api.buf_get_mark(0, ">")?.row;
                if start_line > end_line {
                    std::mem::swap(&mut start_line, &mut end_line);
                }
                toggle_range_inner(lua, start_line, end_line)
            })?,
        )?;
        Ok(tbl)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![ActionSpec::new(keys::TOGGLE_LINE.key, toggle_line_action)]
    }
}
