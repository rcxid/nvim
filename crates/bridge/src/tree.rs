use mlua::prelude::*;

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "list",
        lua.create_function(
            |lua,
             (root, expanded_dirs, show_hidden, include_git): (
                String,
                Vec<String>,
                bool,
                Option<bool>,
            )| {
                let nodes = nvim_tree::build_tree(&root, &expanded_dirs, show_hidden);
                let git_map = if include_git.unwrap_or(false) {
                    Some(nvim_git::repo_status(&root))
                } else {
                    None
                };

                let out = lua.create_table_with_capacity(nodes.len(), 0)?;
                for (idx, node) in nodes.into_iter().enumerate() {
                    let row = lua.create_table_with_capacity(0, 6)?;
                    if let Some(ref map) = git_map {
                        let key = node.path.replace('\\', "/");
                        if let Some(status) = map.get(&key) {
                            row.set("git_status", status.as_str())?;
                        }
                    }
                    row.set("path", node.path)?;
                    row.set("name", node.name)?;
                    row.set("depth", node.depth)?;
                    row.set("is_dir", node.is_dir)?;
                    row.set("expanded", node.expanded)?;
                    out.set(idx + 1, row)?;
                }

                // Also expose the propagated Git status for `root` itself.
                if let Some(ref map) = git_map {
                    let root_key = root.replace('\\', "/");
                    if let Some(status) = map.get(&root_key) {
                        out.set("root_git_status", status.as_str())?;
                    }
                }
                Ok(out)
            },
        )?,
    )?;
    Ok(tbl)
}
