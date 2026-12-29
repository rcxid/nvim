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

#[mlua::lua_module]
fn nvim_core(lua: &Lua) -> LuaResult<LuaTable> {
    let schemas: Vec<PluginSpec> = MODULES
        .iter()
        .filter_map(|entry| (entry.schema)())
        .collect();
    nvim_sdk::settings::register_schemas(lua, schemas)?;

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
    nvim_sdk::settings::register_options(
        lua,
        nvim_dock::PLUGIN_ID,
        nvim_dock::keys::LEFT_ITEMS.key,
        dock_action_ids.clone(),
    )?;
    nvim_sdk::settings::register_options(
        lua,
        nvim_dock::PLUGIN_ID,
        nvim_dock::keys::RIGHT_ITEMS.key,
        dock_action_ids,
    )?;
    nvim_sdk::settings::register_options(
        lua,
        nvim_dock::PLUGIN_ID,
        nvim_dock::keys::INFO_LEFT_ITEMS.key,
        dock_info_ids.clone(),
    )?;
    nvim_sdk::settings::register_options(
        lua,
        nvim_dock::PLUGIN_ID,
        nvim_dock::keys::INFO_RIGHT_ITEMS.key,
        dock_info_ids,
    )?;

    // Register conditional visibility rules for Agent backend-specific settings.
    let cli_val = nvim_core_types::settings::SettingValue::String("cli".into());
    let custom_val = nvim_core_types::settings::SettingValue::String("custom".into());
    let http_val = nvim_core_types::settings::SettingValue::String("http".into());
    nvim_sdk::settings::register_visibility(
        lua,
        nvim_agent::PLUGIN_ID,
        nvim_agent::keys::CLI_PRESET.key,
        nvim_agent::keys::BACKEND.key,
        cli_val,
    )?;
    nvim_sdk::settings::register_visibility(
        lua,
        nvim_agent::PLUGIN_ID,
        nvim_agent::keys::CLI_CMD.key,
        nvim_agent::keys::CLI_PRESET.key,
        custom_val,
    )?;
    for key in [
        nvim_agent::keys::BASE_URL.key,
        nvim_agent::keys::MODEL.key,
        nvim_agent::keys::API_KEY_ENV.key,
        nvim_agent::keys::MAX_STEPS.key,
        nvim_agent::keys::AUTO_APPROVE_READ.key,
    ] {
        nvim_sdk::settings::register_visibility(
            lua,
            nvim_agent::PLUGIN_ID,
            key,
            nvim_agent::keys::BACKEND.key,
            http_val.clone(),
        )?;
    }

    let mut actions = Vec::new();
    for entry in MODULES {
        for spec in (entry.actions)() {
            actions.push(nvim_sdk::settings::RegisteredAction {
                id: format!("{}.{}", entry.name, spec.key),
                handler: spec.handler,
            });
        }
    }
    nvim_sdk::settings::register_actions(lua, actions)?;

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
