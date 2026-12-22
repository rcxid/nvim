//! Strongly-typed Settings manager implemented in Rust via `crate::nvim::NvimApi`.
//!
//! Stores user overrides in `AppData`, reads/writes `stdpath("data")/nvim_core/settings.toml`
//! directly with the `toml` crate (no JSON round-trip), detects keymap conflicts, and
//! dynamically applies/removes keymaps.

use std::{collections::HashMap, fs, path::Path};

use mlua::prelude::*;
use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

use crate::{nvim, plugin::Plugin};

#[derive(Debug, Clone)]
pub struct ConflictEntry {
    pub mode: String,
    pub lhs: String,
    pub actions: Vec<String>,
}

struct BoundKeymap {
    mode: String,
    lhs: String,
}

#[derive(Default)]
struct SettingsState {
    schemas: Vec<PluginSpec>,
    overrides: HashMap<String, HashMap<String, SettingValue>>,
    actions: HashMap<String, LuaFunction>,
    bound_keymaps: Vec<BoundKeymap>,
}

fn ensure_state(lua: &Lua) {
    if lua.app_data_ref::<SettingsState>().is_none() {
        lua.set_app_data(SettingsState::default());
    }
}

/// Register plugin setting schemas once from the host (`bridge`).
pub fn register_schemas(lua: &Lua, schemas: Vec<PluginSpec>) -> LuaResult<()> {
    let mut st = nvim::state_mut::<SettingsState>(lua)?;
    st.schemas = schemas;
    Ok(())
}

pub fn collect_schemas(lua: &Lua) -> Vec<PluginSpec> {
    nvim::state_ref::<SettingsState>(lua)
        .map(|st| st.schemas.clone())
        .unwrap_or_default()
}

fn find_item(lua: &Lua, plugin_id: &str, key: &str) -> Option<(PluginSpec, SettingItem)> {
    for spec in collect_schemas(lua) {
        if spec.id == plugin_id {
            for item in spec.settings.iter().cloned() {
                if item.key == key {
                    return Some((spec, item));
                }
            }
        }
    }
    None
}

pub fn config_path_str(lua: &Lua) -> LuaResult<String> {
    let data = nvim::api(lua)?.stdpath("data")?;
    Ok(Path::new(&data)
        .join("nvim_core")
        .join("settings.toml")
        .to_string_lossy()
        .to_string())
}

fn toml_to_setting_value(value: &toml::Value) -> Option<SettingValue> {
    match value {
        toml::Value::Boolean(b) => Some(SettingValue::Bool(*b)),
        toml::Value::Integer(n) => Some(SettingValue::Int(*n)),
        toml::Value::String(s) => Some(SettingValue::String(s.clone())),
        toml::Value::Array(arr) => {
            let mut list = Vec::new();
            for item in arr {
                if let toml::Value::String(s) = item {
                    list.push(s.clone());
                }
            }
            Some(SettingValue::StringList(list))
        }
        _ => None,
    }
}

fn setting_value_to_toml(value: &SettingValue) -> toml::Value {
    match value {
        SettingValue::Bool(b) => toml::Value::Boolean(*b),
        SettingValue::Int(n) => toml::Value::Integer(*n),
        SettingValue::String(s) => toml::Value::String(s.clone()),
        SettingValue::StringList(list) => {
            toml::Value::Array(list.iter().cloned().map(toml::Value::String).collect())
        }
    }
}

pub fn setting_value_to_lua(lua: &Lua, val: &SettingValue) -> LuaResult<LuaValue> {
    match val {
        SettingValue::Bool(b) => Ok(LuaValue::Boolean(*b)),
        SettingValue::Int(n) => Ok(LuaValue::Integer(*n)),
        SettingValue::String(s) => Ok(LuaValue::String(lua.create_string(s)?)),
        SettingValue::StringList(list) => {
            Ok(LuaValue::Table(lua.create_sequence_from(list.clone())?))
        }
    }
}

fn lua_to_setting_value(val: LuaValue) -> LuaResult<SettingValue> {
    match val {
        LuaValue::Boolean(b) => Ok(SettingValue::Bool(b)),
        LuaValue::Integer(n) => Ok(SettingValue::Int(n)),
        LuaValue::Number(n) => Ok(SettingValue::Int(n.floor() as i64)),
        LuaValue::String(s) => Ok(SettingValue::String(s.to_str()?.to_string())),
        LuaValue::Table(t) => {
            let list: Vec<String> = t.sequence_values::<String>().flatten().collect();
            Ok(SettingValue::StringList(list))
        }
        _ => Err(LuaError::runtime("unsupported setting value type")),
    }
}

fn normalize_lhs_list(value: &SettingValue) -> Vec<String> {
    match value {
        SettingValue::String(s) if !s.is_empty() => vec![s.clone()],
        SettingValue::StringList(list) => list.iter().filter(|s| !s.is_empty()).cloned().collect(),
        _ => Vec::new(),
    }
}

pub fn load_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let path = config_path_str(lua)?;
    let Ok(content) = fs::read_to_string(&path) else {
        nvim::state_mut::<SettingsState>(lua)?.overrides.clear();
        return Ok(());
    };

    if content.trim().is_empty() {
        nvim::state_mut::<SettingsState>(lua)?.overrides.clear();
        return Ok(());
    }

    let parsed: toml::Value = match toml::from_str(&content) {
        Ok(v) => v,
        Err(err) => {
            let _ =
                nvim::api(lua)?.notify_warn(&format!("nvim_core: failed to parse {path}: {err}"));
            nvim::state_mut::<SettingsState>(lua)?.overrides.clear();
            return Ok(());
        }
    };

    let mut overrides: HashMap<String, HashMap<String, SettingValue>> = HashMap::new();
    if let Some(plugins_tbl) = parsed.get("plugins").and_then(toml::Value::as_table) {
        for (plugin_id, plugin_val) in plugins_tbl {
            if let Some(kv) = plugin_val.as_table() {
                let mut inner = HashMap::new();
                for (k, v) in kv {
                    if let Some(sv) = toml_to_setting_value(v) {
                        inner.insert(k.clone(), sv);
                    }
                }
                if !inner.is_empty() {
                    overrides.insert(plugin_id.clone(), inner);
                }
            }
        }
    }

    nvim::state_mut::<SettingsState>(lua)?.overrides = overrides;
    Ok(())
}

pub fn save_inner(lua: &Lua) -> LuaResult<String> {
    ensure_state(lua);
    let schemas = collect_schemas(lua);
    let mut plugins_tbl = toml::map::Map::new();

    {
        let st = nvim::state_ref::<SettingsState>(lua)?;
        for spec in &schemas {
            if let Some(plugin_ov) = st.overrides.get(&spec.id) {
                let mut item_tbl = toml::map::Map::new();
                for item in &spec.settings {
                    if let Some(val) = plugin_ov.get(&item.key) {
                        if val != &item.default {
                            item_tbl.insert(item.key.clone(), setting_value_to_toml(val));
                        }
                    }
                }
                if !item_tbl.is_empty() {
                    plugins_tbl.insert(spec.id.clone(), toml::Value::Table(item_tbl));
                }
            }
        }
    }

    let mut root = toml::map::Map::new();
    root.insert("plugins".to_string(), toml::Value::Table(plugins_tbl));
    let mut toml_str = toml::to_string_pretty(&toml::Value::Table(root))
        .map_err(|e| LuaError::runtime(format!("failed to serialize TOML: {e}")))?;
    if !toml_str.ends_with('\n') {
        toml_str.push('\n');
    }

    let path = config_path_str(lua)?;
    if let Some(parent) = Path::new(&path).parent() {
        fs::create_dir_all(parent)
            .map_err(|e| LuaError::runtime(format!("failed to create config dir: {e}")))?;
    }
    fs::write(&path, toml_str)
        .map_err(|e| LuaError::runtime(format!("failed to write {path}: {e}")))?;
    Ok(path)
}

fn get_override(lua: &Lua, plugin_id: &str, key: &str) -> Option<SettingValue> {
    ensure_state(lua);
    let st = nvim::state_ref::<SettingsState>(lua).ok()?;
    st.overrides.get(plugin_id)?.get(key).cloned()
}

pub fn get_value(lua: &Lua, plugin_id: &str, key: &str) -> Option<SettingValue> {
    get_override(lua, plugin_id, key)
        .or_else(|| find_item(lua, plugin_id, key).map(|(_, item)| item.default))
}

pub fn get_bool(lua: &Lua, plugin_id: &str, key: &str) -> bool {
    if let Some(SettingValue::Bool(b)) = get_override(lua, plugin_id, key) {
        return b;
    }
    match find_item(lua, plugin_id, key).map(|(_, item)| item.default) {
        Some(SettingValue::Bool(b)) => b,
        _ => {
            debug_assert!(false, "unknown or non-bool setting: {plugin_id}.{key}");
            false
        }
    }
}

pub fn get_int(lua: &Lua, plugin_id: &str, key: &str) -> i64 {
    if let Some(SettingValue::Int(n)) = get_override(lua, plugin_id, key) {
        return n;
    }
    match find_item(lua, plugin_id, key).map(|(_, item)| item.default) {
        Some(SettingValue::Int(n)) => n,
        _ => {
            debug_assert!(false, "unknown or non-int setting: {plugin_id}.{key}");
            0
        }
    }
}

pub fn get_string(lua: &Lua, plugin_id: &str, key: &str) -> String {
    if let Some(SettingValue::String(s)) = get_override(lua, plugin_id, key) {
        return s;
    }
    match find_item(lua, plugin_id, key).map(|(_, item)| item.default) {
        Some(SettingValue::String(s)) => s,
        _ => {
            debug_assert!(false, "unknown or non-string setting: {plugin_id}.{key}");
            String::new()
        }
    }
}

pub fn get_string_list(lua: &Lua, plugin_id: &str, key: &str) -> Vec<String> {
    match get_value(lua, plugin_id, key) {
        Some(SettingValue::StringList(list)) => list,
        Some(SettingValue::String(s)) if !s.is_empty() => vec![s],
        _ => Vec::new(),
    }
}

pub fn set_value(
    lua: &Lua,
    plugin_id: &str,
    key: &str,
    value: SettingValue,
    save: bool,
) -> LuaResult<()> {
    ensure_state(lua);
    let Some((_, item)) = find_item(lua, plugin_id, key) else {
        return Err(LuaError::runtime(format!(
            "nvim_core: unknown setting {plugin_id}.{key}"
        )));
    };
    let is_keymap = matches!(item.kind, SettingKind::Keymap { .. });

    {
        let mut st = nvim::state_mut::<SettingsState>(lua)?;
        let plugin_ov = st.overrides.entry(plugin_id.to_string()).or_default();
        if value == item.default {
            plugin_ov.remove(key);
        } else {
            plugin_ov.insert(key.to_string(), value);
        }
    }

    if is_keymap {
        apply_keymaps_inner(lua)?;
    }
    if save {
        let _ = save_inner(lua)?;
    }
    Ok(())
}

/// Zero-overhead scoped settings handle bound to a single `plugin_id`.
pub struct PluginSettings<'a> {
    lua: &'a Lua,
    plugin_id: &'static str,
}

impl<'a> PluginSettings<'a> {
    pub const fn new(lua: &'a Lua, plugin_id: &'static str) -> Self {
        Self { lua, plugin_id }
    }

    pub fn get_value(&self, key: &str) -> Option<SettingValue> {
        get_value(self.lua, self.plugin_id, key)
    }

    pub fn get_bool(&self, key: &str) -> bool {
        get_bool(self.lua, self.plugin_id, key)
    }

    pub fn get_int(&self, key: &str) -> i64 {
        get_int(self.lua, self.plugin_id, key)
    }

    pub fn get_string(&self, key: &str) -> String {
        get_string(self.lua, self.plugin_id, key)
    }

    pub fn get_string_list(&self, key: &str) -> Vec<String> {
        get_string_list(self.lua, self.plugin_id, key)
    }

    pub fn set_value(&self, key: &str, value: SettingValue, save: bool) -> LuaResult<()> {
        set_value(self.lua, self.plugin_id, key, value, save)
    }
}

pub fn detect_conflicts_raw(lua: &Lua) -> Vec<ConflictEntry> {
    let mut seen: HashMap<(String, String), Vec<String>> = HashMap::new();
    for spec in collect_schemas(lua) {
        for item in spec.settings {
            if let SettingKind::Keymap { modes } = item.kind {
                let action_id = format!("{}.{}", spec.id, item.key);
                let val = get_value(lua, &spec.id, &item.key).unwrap_or(item.default);
                let lhs_list = normalize_lhs_list(&val);
                for mode in modes {
                    for lhs in &lhs_list {
                        seen.entry((mode.clone(), lhs.clone()))
                            .or_default()
                            .push(action_id.clone());
                    }
                }
            }
        }
    }

    let mut conflicts: Vec<ConflictEntry> = seen
        .into_iter()
        .filter_map(|((mode, lhs), actions)| {
            (actions.len() > 1).then_some(ConflictEntry { mode, lhs, actions })
        })
        .collect();
    conflicts.sort_by(|a, b| a.mode.cmp(&b.mode).then_with(|| a.lhs.cmp(&b.lhs)));
    conflicts
}

fn apply_keymaps_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let old_bindings: Vec<BoundKeymap> = {
        let mut st = nvim::state_mut::<SettingsState>(lua)?;
        std::mem::take(&mut st.bound_keymaps)
    };

    let api = nvim::api(lua)?;
    for b in old_bindings {
        let _ = api.keymap_del(&b.mode, &b.lhs);
    }

    for c in detect_conflicts_raw(lua) {
        let _ = api.notify_warn(&format!(
            "nvim_core: keymap conflict in mode '{}' for '{}': {}",
            c.mode,
            c.lhs,
            c.actions.join(", ")
        ));
    }

    let mut new_bindings = Vec::new();
    for spec in collect_schemas(lua) {
        for item in spec.settings {
            if let SettingKind::Keymap { modes } = item.kind {
                let action_id = format!("{}.{}", spec.id, item.key);
                let handler = nvim::state_ref::<SettingsState>(lua)?
                    .actions
                    .get(&action_id)
                    .cloned();
                let Some(handler) = handler else {
                    continue;
                };
                let val = get_value(lua, &spec.id, &item.key).unwrap_or(item.default);
                let lhs_list = normalize_lhs_list(&val);
                let opts = lua.create_table_with_capacity(0, 1)?;
                opts.set("desc", format!("{} (nvim_core)", item.label))?;
                for mode in modes {
                    for lhs in &lhs_list {
                        api.keymap_set(&mode, lhs, handler.clone(), &opts)?;
                        new_bindings.push(BoundKeymap {
                            mode: mode.clone(),
                            lhs: lhs.clone(),
                        });
                    }
                }
            }
        }
    }

    nvim::state_mut::<SettingsState>(lua)?.bound_keymaps = new_bindings;
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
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
        lua.create_function(|lua, ()| {
            let specs = collect_schemas(lua);
            nvim_core_types::settings::schemas_to_json(&specs).map_err(LuaError::runtime)
        })?,
    )?;

    tbl.set(
        "config_path",
        lua.create_function(|lua, ()| config_path_str(lua))?,
    )?;
    tbl.set("load", lua.create_function(|lua, ()| load_inner(lua))?)?;
    tbl.set("save", lua.create_function(|lua, ()| save_inner(lua))?)?;
    tbl.set(
        "get",
        lua.create_function(|lua, (plugin_id, key): (String, String)| {
            match get_value(lua, &plugin_id, &key) {
                Some(v) => setting_value_to_lua(lua, &v),
                None => Ok(LuaValue::Nil),
            }
        })?,
    )?;
    tbl.set(
        "set",
        lua.create_function(
            |lua, (plugin_id, key, val, opts): (String, String, LuaValue, Option<LuaTable>)| {
                let save = match opts {
                    Some(t) => t.get::<Option<bool>>("save")?.unwrap_or(true),
                    None => true,
                };
                let sv = lua_to_setting_value(val)?;
                set_value(lua, &plugin_id, &key, sv, save)
            },
        )?,
    )?;
    tbl.set(
        "register_action",
        lua.create_function(|lua, (action_id, handler): (String, LuaFunction)| {
            ensure_state(lua);
            nvim::state_mut::<SettingsState>(lua)?
                .actions
                .insert(action_id, handler);
            Ok(())
        })?,
    )?;
    tbl.set(
        "detect_conflicts",
        lua.create_function(|lua, ()| {
            let conflicts = detect_conflicts_raw(lua);
            let out = lua.create_table_with_capacity(conflicts.len(), 0)?;
            for (idx, c) in conflicts.into_iter().enumerate() {
                let row = lua.create_table_with_capacity(0, 3)?;
                row.set("mode", c.mode)?;
                row.set("lhs", c.lhs)?;
                row.set("actions", lua.create_sequence_from(c.actions)?)?;
                out.set(idx + 1, row)?;
            }
            Ok(out)
        })?,
    )?;
    tbl.set(
        "apply_keymaps",
        lua.create_function(|lua, ()| apply_keymaps_inner(lua))?,
    )?;
    tbl.set(
        "reload",
        lua.create_function(|lua, ()| {
            load_inner(lua)?;
            apply_keymaps_inner(lua)
        })?,
    )?;

    Ok(tbl)
}

pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    const NAME: &'static str = "settings";

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        build(lua)
    }
}
