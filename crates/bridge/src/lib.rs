mod comment;
mod debug;
mod finder;
mod git;
mod nvim;
mod scratch;
mod session;
mod settings;
mod settings_ui;
mod split_float;
mod tree;

use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;

pub(crate) struct ModuleEntry {
    pub(crate) name: &'static str,
    pub(crate) build: fn(&Lua) -> LuaResult<LuaTable>,
    pub(crate) schema: Option<fn() -> PluginSpec>,
}

pub(crate) const MODULES: &[ModuleEntry] = &[
    ModuleEntry {
        name: "comment",
        build: comment::build,
        schema: Some(nvim_comment::plugin_spec),
    },
    ModuleEntry {
        name: "debug",
        build: debug::build,
        schema: None,
    },
    ModuleEntry {
        name: "finder",
        build: finder::build,
        schema: Some(nvim_finder::plugin_spec),
    },
    ModuleEntry {
        name: "git",
        build: git::build,
        schema: None,
    },
    ModuleEntry {
        name: "scratch",
        build: scratch::build,
        schema: Some(nvim_scratch::plugin_spec),
    },
    ModuleEntry {
        name: "session",
        build: session::build,
        schema: Some(nvim_session::plugin_spec),
    },
    ModuleEntry {
        name: "settings",
        build: settings::build,
        schema: None,
    },
    ModuleEntry {
        name: "settings_ui",
        build: settings_ui::build,
        schema: None,
    },
    ModuleEntry {
        name: "split_float",
        build: split_float::build,
        schema: None,
    },
    ModuleEntry {
        name: "tree",
        build: tree::build,
        schema: Some(nvim_tree::plugin_spec),
    },
];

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
