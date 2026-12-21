use mlua::prelude::*;

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;

    tbl.set(
        "normalize_ext",
        lua.create_function(|_, ext: String| {
            nvim_scratch::normalize_ext(&ext).map_err(LuaError::runtime)
        })?,
    )?;

    tbl.set(
        "create",
        lua.create_function(
            |_, (dir, name, ext, date): (String, String, String, Option<String>)| match date {
                Some(d) => nvim_scratch::create_file_with_date(&dir, &name, &ext, &d)
                    .map_err(LuaError::runtime),
                None => nvim_scratch::create_file(&dir, &name, &ext).map_err(LuaError::runtime),
            },
        )?,
    )?;

    tbl.set(
        "list",
        lua.create_function(|lua, dir: String| {
            let files = nvim_scratch::list_files(&dir);
            let out = lua.create_table_with_capacity(files.len(), 0)?;
            for (idx, file) in files.into_iter().enumerate() {
                let row = lua.create_table_with_capacity(0, 4)?;
                row.set("path", file.path)?;
                row.set("name", file.name)?;
                row.set("size", file.size)?;
                row.set("modified_secs", file.modified_secs)?;
                out.set(idx + 1, row)?;
            }
            Ok(out)
        })?,
    )?;

    tbl.set(
        "preview",
        lua.create_function(|lua, (path, max_lines): (String, usize)| {
            let lines = nvim_scratch::read_preview(&path, max_lines).map_err(LuaError::runtime)?;
            lua.create_sequence_from(lines)
        })?,
    )?;

    tbl.set(
        "delete",
        lua.create_function(|_, (dir, target): (String, String)| {
            nvim_scratch::delete_file(&dir, &target).map_err(LuaError::runtime)
        })?,
    )?;

    Ok(tbl)
}
