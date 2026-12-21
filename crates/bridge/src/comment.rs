use mlua::prelude::*;

use crate::nvim;

fn effective_pad_space(lua: &Lua) -> bool {
    let res: LuaResult<LuaValue> = (|| {
        let require: LuaFunction = lua.globals().get("require")?;
        let settings: LuaTable = require.call("config.settings")?;
        let get: LuaFunction = settings.get("get")?;
        get.call(("comment", "pad_space"))
    })();
    !matches!(res, Ok(LuaValue::Boolean(false)))
}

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

    let pad_space = effective_pad_space(lua);
    let updated = nvim_comment::toggle_lines_with_options(&lines, &commentstring, pad_space);
    api.buf_set_lines(bufnr, start_idx, end_idx, false, updated)
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    let toggle_lines =
        lua.create_function(|lua, (lines, commentstring): (Vec<String>, String)| {
            let out = nvim_comment::toggle_lines(&lines, &commentstring);
            lua.create_sequence_from(out)
        })?;
    let toggle_lines_with_options = lua.create_function(
        |lua, (lines, commentstring, pad_space): (Vec<String>, String, bool)| {
            let out = nvim_comment::toggle_lines_with_options(&lines, &commentstring, pad_space);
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
            let line = nvim::api(lua)?.win_get_cursor(0)?.0;
            toggle_range_inner(lua, line, line)
        })?,
    )?;
    tbl.set(
        "toggle_visual_selection",
        lua.create_function(|lua, ()| {
            let api = nvim::api(lua)?;
            let mut start_line = api.buf_get_mark(0, "<")?.0;
            let mut end_line = api.buf_get_mark(0, ">")?.0;
            if start_line > end_line {
                std::mem::swap(&mut start_line, &mut end_line);
            }
            toggle_range_inner(lua, start_line, end_line)
        })?,
    )?;
    Ok(tbl)
}
