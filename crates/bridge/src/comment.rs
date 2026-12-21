use mlua::prelude::*;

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
    Ok(tbl)
}
