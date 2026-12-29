mod debug;

use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::ModuleEntry;

const MODULES: &[ModuleEntry] = &[
    ModuleEntry::of::<nvim_accel_jk::AccelJkPlugin>(),
    ModuleEntry::of::<nvim_agent::AgentPlugin>(),
    ModuleEntry::of::<nvim_autopairs::AutopairsPlugin>(),
    ModuleEntry::of::<nvim_color::ColorPlugin>(),
    ModuleEntry::of::<nvim_comment::CommentPlugin>(),
    ModuleEntry::of::<nvim_crates::CratesPlugin>(),
    ModuleEntry::of::<debug::DebugPlugin>(),
    ModuleEntry::of::<nvim_dock::DockPlugin>(),
    ModuleEntry::of::<nvim_finder::FinderPlugin>(),
    ModuleEntry::of::<nvim_git::GitPlugin>(),
    ModuleEntry::of::<nvim_im::ImPlugin>(),
    ModuleEntry::of::<nvim_indent_line::IndentLinePlugin>(),
    ModuleEntry::of::<nvim_rust::RustPlugin>(),
    ModuleEntry::of::<nvim_scratch::ScratchPlugin>(),
    ModuleEntry::of::<nvim_session::SessionPlugin>(),
    ModuleEntry::of::<nvim_sdk::settings::SettingsPlugin>(),
    ModuleEntry::of::<nvim_settings_ui::SettingsUiPlugin>(),
    ModuleEntry::of::<nvim_tabline::TablinePlugin>(),
    ModuleEntry::of::<nvim_terminal::TerminalPlugin>(),
    ModuleEntry::of::<nvim_theme::ThemePlugin>(),
    ModuleEntry::of::<nvim_tree::TreePlugin>(),
    ModuleEntry::of::<nvim_treesitter::TreesitterPlugin>(),
    ModuleEntry::of::<nvim_which_key::WhichKeyPlugin>(),
];

fn register_schemas(lua: &Lua) -> LuaResult<()> {
    let schemas: Vec<PluginSpec> = MODULES
        .iter()
        .filter_map(|entry| (entry.schema)())
        .collect();
    nvim_sdk::settings::register_schemas(lua, schemas)
}

fn register_dock(lua: &Lua) -> LuaResult<()> {
    let dock_items: Vec<nvim_core_types::dock::DockItemSpec> = MODULES
        .iter()
        .flat_map(|entry| (entry.dock_items)())
        .collect();
    let dock_action_ids: Vec<String> = dock_items
        .iter()
        .filter(|it| it.kind == nvim_core_types::dock::DockItemKind::Action)
        .map(|it| it.id.to_string())
        .collect();
    let dock_info_ids: Vec<String> = dock_items
        .iter()
        .filter(|it| it.kind == nvim_core_types::dock::DockItemKind::Info)
        .map(|it| it.id.to_string())
        .collect();
    nvim_sdk::dock::register_items(lua, dock_items)?;
    for key in [
        nvim_dock::keys::LEFT_ITEMS.key,
        nvim_dock::keys::RIGHT_ITEMS.key,
    ] {
        nvim_sdk::settings::register_options(
            lua,
            nvim_dock::PLUGIN_ID,
            key,
            dock_action_ids.clone(),
        )?;
    }
    for key in [
        nvim_dock::keys::INFO_LEFT_ITEMS.key,
        nvim_dock::keys::INFO_RIGHT_ITEMS.key,
    ] {
        nvim_sdk::settings::register_options(
            lua,
            nvim_dock::PLUGIN_ID,
            key,
            dock_info_ids.clone(),
        )?;
    }
    Ok(())
}

fn register_visibility_rules(lua: &Lua) -> LuaResult<()> {
    for entry in MODULES {
        for rule in (entry.visibility)() {
            nvim_sdk::settings::register_visibility(
                lua,
                entry.name,
                rule.key,
                rule.depends_on_key,
                rule.equals,
            )?;
        }
    }
    Ok(())
}

fn register_actions(lua: &Lua) -> LuaResult<()> {
    let mut actions = Vec::new();
    for entry in MODULES {
        for spec in (entry.actions)() {
            actions.push(nvim_sdk::settings::RegisteredAction {
                id: format!("{}.{}", entry.name, spec.key),
                handler: spec.handler,
            });
        }
    }
    nvim_sdk::settings::register_actions(lua, actions)
}

fn register_commands(lua: &Lua) -> LuaResult<()> {
    let api = nvim_sdk::nvim::api(lua)?;
    for entry in MODULES {
        for cmd in (entry.commands)() {
            let opts = lua.create_table_with_capacity(0, 3)?;
            opts.set("desc", cmd.desc)?;
            if cmd.range {
                opts.set("range", true)?;
            }
            if cmd.optional_arg {
                opts.set("nargs", "?")?;
            }
            let handler = cmd.handler;
            api.create_user_command(
                cmd.name,
                lua.create_function(move |lua, cmd_opts: LuaTable| handler(lua, &cmd_opts))?,
                &opts,
            )?;
        }
    }
    Ok(())
}

fn build_exports(lua: &Lua) -> LuaResult<LuaTable> {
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

#[mlua::lua_module]
fn nvim_core(lua: &Lua) -> LuaResult<LuaTable> {
    register_schemas(lua)?;
    register_dock(lua)?;
    register_visibility_rules(lua)?;
    register_actions(lua)?;
    register_commands(lua)?;
    build_exports(lua)
}
