use mlua::prelude::*;

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "list",
        lua.create_function(
            |lua, (root, expanded_dirs, show_hidden): (String, Vec<String>, bool)| {
                let nodes = nvim_tree::build_tree(&root, &expanded_dirs, show_hidden);
                let out = lua.create_table_with_capacity(nodes.len(), 0)?;
                for (idx, node) in nodes.into_iter().enumerate() {
                    let row = lua.create_table_with_capacity(0, 5)?;
                    row.set("path", node.path)?;
                    row.set("name", node.name)?;
                    row.set("depth", node.depth)?;
                    row.set("is_dir", node.is_dir)?;
                    row.set("expanded", node.expanded)?;
                    out.set(idx + 1, row)?;
                }
                Ok(out)
            },
        )?,
    )?;
    Ok(tbl)
}
