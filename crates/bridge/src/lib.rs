use mlua::prelude::*;

fn build_comment_module(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    let toggle_lines = lua.create_function(|lua, (lines, commentstring): (Vec<String>, String)| {
        let out = nvim_comment::toggle_lines(&lines, &commentstring);
        lua.create_sequence_from(out)
    })?;
    tbl.set("toggle_lines", toggle_lines)?;
    Ok(tbl)
}

#[mlua::lua_module]
fn nvim_core(lua: &Lua) -> LuaResult<LuaTable> {
    let exports = lua.create_table()?;
    exports.set("version", nvim_core_types::version())?;

    // Lazy submodule loader: only constructs each plugin table on first access.
    let mt = lua.create_table()?;
    mt.set(
        "__index",
        lua.create_function(|lua, (tbl, key): (LuaTable, String)| match key.as_str() {
            "comment" => {
                let module = build_comment_module(lua)?;
                tbl.raw_set("comment", module.clone())?;
                Ok(LuaValue::Table(module))
            }
            _ => Ok(LuaValue::Nil),
        })?,
    )?;
    exports.set_metatable(Some(mt))?;

    Ok(exports)
}
