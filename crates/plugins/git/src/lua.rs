use mlua::prelude::*;
use nvim_sdk::plugin::Plugin;

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "status",
        lua.create_function(|lua, root: String| {
            let map = crate::repo_status(&root);
            let out = lua.create_table_with_capacity(0, map.len())?;
            for (path, status) in map {
                out.set(path, status.as_str())?;
            }
            Ok(out)
        })?,
    )?;
    tbl.set(
        "branch",
        lua.create_function(|_, dir: String| Ok(crate::current_branch(&dir)))?,
    )?;
    Ok(tbl)
}

pub struct GitPlugin;

impl Plugin for GitPlugin {
    const NAME: &'static str = "git";

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        build(lua)
    }
}
