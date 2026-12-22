mod debug;

use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;

struct ModuleEntry {
    name: &'static str,
    build: fn(&Lua) -> LuaResult<LuaTable>,
    schema: Option<fn() -> PluginSpec>,
}

const MODULES: &[ModuleEntry] = &[
    ModuleEntry {
        name: "comment",
        build: nvim_comment::lua::build,
        schema: Some(nvim_comment::plugin_spec),
    },
    ModuleEntry {
        name: "debug",
        build: debug::build,
        schema: None,
    },
    ModuleEntry {
        name: "finder",
        build: nvim_finder::lua::build,
        schema: Some(nvim_finder::plugin_spec),
    },
    ModuleEntry {
        name: "git",
        build: nvim_git::lua::build,
        schema: None,
    },
    ModuleEntry {
        name: "scratch",
        build: nvim_scratch::lua::build,
        schema: Some(nvim_scratch::plugin_spec),
    },
    ModuleEntry {
        name: "session",
        build: nvim_session::lua::build,
        schema: Some(nvim_session::plugin_spec),
    },
    ModuleEntry {
        name: "settings",
        build: nvim_sdk::settings::build,
        schema: None,
    },
    ModuleEntry {
        name: "settings_ui",
        build: nvim_settings_ui::build,
        schema: None,
    },
    ModuleEntry {
        name: "split_float",
        build: nvim_ui::split_float::build,
        schema: None,
    },
    ModuleEntry {
        name: "tree",
        build: nvim_tree::lua::build,
        schema: Some(nvim_tree::plugin_spec),
    },
];

#[mlua::lua_module]
fn nvim_core(lua: &Lua) -> LuaResult<LuaTable> {
    let schemas: Vec<PluginSpec> = MODULES
        .iter()
        .filter_map(|entry| entry.schema.map(|f| f()))
        .collect();
    nvim_sdk::settings::register_schemas(lua, schemas)?;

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
