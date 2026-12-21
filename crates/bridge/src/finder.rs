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
        "grep_files",
        lua.create_function(
            |lua, (root, files, query, max_results): (String, Vec<String>, String, usize)| {
                let matches = nvim_finder::grep_files(&root, &files, &query, max_results);
                let out = lua.create_table_with_capacity(matches.len(), 0)?;
                for (idx, item) in matches.into_iter().enumerate() {
                    let row = lua.create_table_with_capacity(0, 4)?;
                    row.set("rel_path", item.rel_path)?;
                    row.set("line", item.line)?;
                    row.set("col", item.col)?;
                    row.set("text", item.text)?;
                    out.set(idx + 1, row)?;
                }
                Ok(out)
            },
        )?,
    )?;

    tbl.set(
        "preview",
        lua.create_function(
            |lua, (path, max_lines, skip_binary): (String, usize, Option<bool>)| {
                let res = nvim_finder::read_preview_with_options(
                    &path,
                    max_lines,
                    skip_binary.unwrap_or(true),
                )
                .map_err(LuaError::runtime)?;
                match res {
                    nvim_finder::PreviewContent::Binary => {
                        let tbl = lua.create_table()?;
                        tbl.set("is_binary", true)?;
                        tbl.set("lines", lua.create_table()?)?;
                        Ok(tbl)
                    }
                    nvim_finder::PreviewContent::Text(lines) => {
                        let tbl = lua.create_table()?;
                        tbl.set("is_binary", false)?;
                        tbl.set("lines", lua.create_sequence_from(lines)?)?;
                        Ok(tbl)
                    }
                }
            },
        )?,
    )?;

    Ok(tbl)
}
