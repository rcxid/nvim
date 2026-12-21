use mlua::prelude::*;

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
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
            let specs: Vec<_> = crate::MODULES
                .iter()
                .filter_map(|entry| entry.schema.map(|f| f()))
                .collect();
            nvim_core_types::settings::schemas_to_json(&specs).map_err(LuaError::runtime)
        })?,
    )?;

    Ok(tbl)
}
