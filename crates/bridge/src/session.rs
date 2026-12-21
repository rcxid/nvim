use mlua::prelude::*;

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "file_name",
        lua.create_function(|_, cwd: String| Ok(nvim_session::session_file_name(&cwd)))?,
    )?;
    Ok(tbl)
}
