use mlua::prelude::*;

fn build_comment_module(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    let toggle_lines = lua.create_function(|lua, (lines, commentstring): (Vec<String>, String)| {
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

fn build_session_module(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "file_name",
        lua.create_function(|_, cwd: String| Ok(nvim_session::session_file_name(&cwd)))?,
    )?;
    Ok(tbl)
}

fn build_settings_module(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;

    tbl.set(
        "toml_to_json",
        lua.create_function(|_, input: String| {
            nvim_core_types::settings::toml_to_json(&input).map_err(LuaError::runtime)
        })?,
    )?;

    tbl.set(
        "json_to_toml",
        lua.create_function(|_, input: String| {
            nvim_core_types::settings::json_to_toml(&input).map_err(LuaError::runtime)
        })?,
    )?;

    tbl.set(
        "schemas_json",
        lua.create_function(|_, ()| {
            let specs = vec![nvim_comment::plugin_spec(), nvim_session::plugin_spec()];
            nvim_core_types::settings::schemas_to_json(&specs).map_err(LuaError::runtime)
        })?,
    )?;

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
            "session" => {
                let module = build_session_module(lua)?;
                tbl.raw_set("session", module.clone())?;
                Ok(LuaValue::Table(module))
            }
            "settings" => {
                let module = build_settings_module(lua)?;
                tbl.raw_set("settings", module.clone())?;
                Ok(LuaValue::Table(module))
            }
            _ => Ok(LuaValue::Nil),
        })?,
    )?;
    exports.set_metatable(Some(mt))?;

    Ok(exports)
}
