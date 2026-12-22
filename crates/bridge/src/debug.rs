use mlua::prelude::*;
use nvim_sdk::plugin::Plugin;

const KIB: f64 = 1024.0;
const MIB: f64 = 1024.0 * KIB;
const GIB: f64 = 1024.0 * MIB;

fn format_bytes(bytes: usize) -> String {
    // safe: display-only formatting of Lua VM memory usage.
    let bytes = bytes as f64;
    if bytes >= GIB {
        format!("{:.2} GiB", bytes / GIB)
    } else if bytes >= MIB {
        format!("{:.2} MiB", bytes / MIB)
    } else if bytes >= KIB {
        format!("{:.2} KiB", bytes / KIB)
    } else {
        format!("{:.0} B", bytes)
    }
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "used_memory",
        lua.create_function(|lua, ()| {
            Ok(format!(
                "Lua VM used memory: {}",
                format_bytes(lua.used_memory())
            ))
        })?,
    )?;
    tbl.set(
        "gc_collect",
        lua.create_function(|lua, ()| {
            lua.gc_collect()?;
            Ok(())
        })?,
    )?;
    Ok(tbl)
}

pub struct DebugPlugin;

impl Plugin for DebugPlugin {
    const NAME: &'static str = "debug";

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        build(lua)
    }
}
