mod debug;

use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::ModuleEntry;

const MODULES: &[ModuleEntry] = &[
    ModuleEntry::of::<nvim_comment::CommentPlugin>(),
    ModuleEntry::of::<debug::DebugPlugin>(),
    ModuleEntry::of::<nvim_dock::DockPlugin>(),
    ModuleEntry::of::<nvim_finder::FinderPlugin>(),
    ModuleEntry::of::<nvim_git::GitPlugin>(),
    ModuleEntry::of::<nvim_scratch::ScratchPlugin>(),
    ModuleEntry::of::<nvim_session::SessionPlugin>(),
    ModuleEntry::of::<nvim_sdk::settings::SettingsPlugin>(),
    ModuleEntry::of::<nvim_settings_ui::SettingsUiPlugin>(),
    ModuleEntry::of::<nvim_terminal::TerminalPlugin>(),
    ModuleEntry::of::<nvim_tree::TreePlugin>(),
];

#[mlua::lua_module]
fn nvim_core(lua: &Lua) -> LuaResult<LuaTable> {
    let schemas: Vec<PluginSpec> = MODULES
        .iter()
        .filter_map(|entry| (entry.schema)())
        .collect();
    nvim_sdk::settings::register_schemas(lua, schemas)?;

    let dock_items = MODULES
        .iter()
        .flat_map(|entry| (entry.dock_items)())
        .collect();
    nvim_sdk::dock::register_items(lua, dock_items)?;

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
