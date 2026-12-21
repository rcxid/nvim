use mlua::prelude::*;

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "status",
        lua.create_function(|lua, root: String| {
            let map = nvim_git::repo_status(&root);
            let out = lua.create_table_with_capacity(0, map.len())?;
            for (path, status) in map {
                out.set(path, status.as_str())?;
            }
            Ok(out)
        })?,
    )?;
    Ok(tbl)
}
