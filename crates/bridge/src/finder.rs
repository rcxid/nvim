use mlua::prelude::*;

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;

    tbl.set(
        "collect",
        lua.create_function(|lua, (root, show_hidden): (String, bool)| {
            let files = nvim_finder::collect_files(&root, show_hidden);
            lua.create_sequence_from(files)
        })?,
    )?;

    tbl.set(
        "match_files",
        lua.create_function(
            |lua, (files, query, max_results): (Vec<String>, String, usize)| {
                let matches = nvim_finder::match_files(&files, &query, max_results);
                let out = lua.create_table_with_capacity(matches.len(), 0)?;
                for (idx, item) in matches.into_iter().enumerate() {
                    let row = lua.create_table_with_capacity(0, 2)?;
                    row.set("rel_path", item.rel_path)?;
                    row.set("score", item.score)?;
                    out.set(idx + 1, row)?;
                }
                Ok(out)
            },
        )?,
    )?;

    tbl.set(
        "preview",
        lua.create_function(|lua, (path, max_lines): (String, usize)| {
            let lines = nvim_finder::read_preview(&path, max_lines).map_err(LuaError::runtime)?;
            lua.create_sequence_from(lines)
        })?,
    )?;

    Ok(tbl)
}
