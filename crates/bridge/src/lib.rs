use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;

const KIB: f64 = 1024.0;
const MIB: f64 = 1024.0 * KIB;
const GIB: f64 = 1024.0 * MIB;

struct ModuleEntry {
    name: &'static str,
    build: fn(&Lua) -> LuaResult<LuaTable>,
    schema: Option<fn() -> PluginSpec>,
}

const MODULES: &[ModuleEntry] = &[
    ModuleEntry {
        name: "comment",
        build: build_comment_module,
        schema: Some(nvim_comment::plugin_spec),
    },
    ModuleEntry {
        name: "debug",
        build: build_debug_module,
        schema: None,
    },
    ModuleEntry {
        name: "session",
        build: build_session_module,
        schema: Some(nvim_session::plugin_spec),
    },
    ModuleEntry {
        name: "settings",
        build: build_settings_module,
        schema: None,
    },
];

fn format_bytes(bytes: usize) -> String {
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

fn build_debug_module(lua: &Lua) -> LuaResult<LuaTable> {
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
            let specs: Vec<_> = MODULES
                .iter()
                .filter_map(|entry| entry.schema.map(|f| f()))
                .collect();
            nvim_core_types::settings::schemas_to_json(&specs).map_err(LuaError::runtime)
        })?,
    )?;

    Ok(tbl)
}

#[mlua::lua_module]
fn nvim_core(lua: &Lua) -> LuaResult<LuaTable> {
    let exports = lua.create_table()?;
    exports.set("version", nvim_core_types::version())?;
    exports.set(
        "modules",
        lua.create_function(|lua, ()| {
            let names: Vec<&str> = MODULES.iter().map(|entry| entry.name).collect();
            lua.create_sequence_from(names)
        })?,
    )?;

    // Lazy submodule loader driven by the static MODULES registry.
    let mt = lua.create_table()?;
    mt.set(
        "__index",
        lua.create_function(|lua, (tbl, key): (LuaTable, String)| {
            match MODULES.iter().find(|entry| entry.name == key.as_str()) {
                Some(entry) => {
                    let module = (entry.build)(lua)?;
                    tbl.raw_set(key, module.clone())?;
                    Ok(LuaValue::Table(module))
                }
                None => Ok(LuaValue::Nil),
            }
        })?,
    )?;
    exports.set_metatable(Some(mt))?;

    Ok(exports)
}
