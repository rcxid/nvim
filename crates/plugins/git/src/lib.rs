//! Lightweight Git status and branch plugin for `nvim_core`.

pub mod core;

pub use core::{GitStatus, current_branch, parse_head_content, parse_porcelain_z, repo_status};

use mlua::prelude::*;
use nvim_sdk::plugin::Plugin;

pub struct GitPlugin;

impl Plugin for GitPlugin {
    const NAME: &'static str = "git";

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        let tbl = lua.create_table()?;
        tbl.set(
            "status",
            lua.create_function(|lua, root: String| {
                let map = core::repo_status(&root);
                let out = lua.create_table_with_capacity(0, map.len())?;
                for (path, status) in map {
                    out.set(path, status.as_str())?;
                }
                Ok(out)
            })?,
        )?;
        tbl.set(
            "branch",
            lua.create_function(|_, dir: String| Ok(core::current_branch(&dir)))?,
        )?;
        Ok(tbl)
    }
}
