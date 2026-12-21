//! Schema-driven dual-pane Settings UI implemented in Rust via `crate::nvim::NvimApi`.

use mlua::prelude::*;
use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

use crate::{nvim, split_float};

#[derive(Clone)]
enum Entry {
    Header { spec: PluginSpec },
    Item { spec: PluginSpec, item: SettingItem },
}

struct SettingsUiState {
    ui: Option<LuaTable>,
    entries: Vec<Option<Entry>>,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            ui: None,
            entries: Vec::new(),
        }
    }
}

fn ensure_state(lua: &Lua) {
    if lua.app_data_ref::<SettingsUiState>().is_none() {
        lua.set_app_data(SettingsUiState::default());
    }
}

fn settings_mod(lua: &Lua) -> LuaResult<LuaTable> {
    let require: LuaFunction = lua.globals().get("require")?;
    require.call("config.settings")
}

fn setting_get(lua: &Lua, plugin_id: &str, key: &str) -> LuaResult<SettingValue> {
    let s = settings_mod(lua)?;
    let get: LuaFunction = s.get("get")?;
    let val: LuaValue = get.call((plugin_id, key))?;
    lua_to_setting_value(val)
}

fn setting_set(lua: &Lua, plugin_id: &str, key: &str, value: &SettingValue) -> LuaResult<()> {
    let s = settings_mod(lua)?;
    let set: LuaFunction = s.get("set")?;
    let lua_val = setting_value_to_lua(lua, value)?;
    set.call((plugin_id, key, lua_val))
}

fn config_path(lua: &Lua) -> LuaResult<String> {
    let s = settings_mod(lua)?;
    let f: LuaFunction = s.get("config_path")?;
    f.call(())
}

struct ConflictEntry {
    mode: String,
    lhs: String,
    actions: Vec<String>,
}

fn detect_conflicts(lua: &Lua) -> LuaResult<Vec<ConflictEntry>> {
    let s = settings_mod(lua)?;
    let f: LuaFunction = s.get("detect_conflicts")?;
    let tbl: LuaTable = f.call(())?;
    let mut out = Vec::new();
    for entry in tbl.sequence_values::<LuaTable>().flatten() {
        let mode: String = entry.get("mode")?;
        let lhs: String = entry.get("lhs")?;
        let actions_tbl: LuaTable = entry.get("actions")?;
        let actions: Vec<String> = actions_tbl.sequence_values::<String>().flatten().collect();
        out.push(ConflictEntry { mode, lhs, actions });
    }
    Ok(out)
}

fn lua_to_setting_value(val: LuaValue) -> LuaResult<SettingValue> {
    match val {
        LuaValue::Boolean(b) => Ok(SettingValue::Bool(b)),
        LuaValue::Integer(n) => Ok(SettingValue::Int(n)),
        LuaValue::Number(n) => Ok(SettingValue::Int(n as i64)),
        LuaValue::String(s) => Ok(SettingValue::String(s.to_str()?.to_string())),
        LuaValue::Table(t) => {
            let list: Vec<String> = t.sequence_values::<String>().flatten().collect();
            Ok(SettingValue::StringList(list))
        }
        _ => Ok(SettingValue::String(String::new())),
    }
}

fn setting_value_to_lua(lua: &Lua, val: &SettingValue) -> LuaResult<LuaValue> {
    match val {
        SettingValue::Bool(b) => Ok(LuaValue::Boolean(*b)),
        SettingValue::Int(n) => Ok(LuaValue::Integer(*n)),
        SettingValue::String(s) => Ok(LuaValue::String(lua.create_string(s)?)),
        SettingValue::StringList(list) => {
            Ok(LuaValue::Table(lua.create_sequence_from(list.clone())?))
        }
    }
}

fn format_value(value: &SettingValue, kind: &SettingKind) -> String {
    match (kind, value) {
        (SettingKind::Bool, SettingValue::Bool(true)) => "[x]".into(),
        (SettingKind::Bool, _) => "[ ]".into(),
        (SettingKind::Keymap { .. }, SettingValue::StringList(list)) => {
            if list.is_empty() {
                "(unbound)".into()
            } else {
                list.join(", ")
            }
        }
        (SettingKind::Keymap { .. }, SettingValue::String(s)) => {
            if s.is_empty() {
                "(unbound)".into()
            } else {
                s.clone()
            }
        }
        (_, SettingValue::StringList(list)) => list.join(", "),
        (_, SettingValue::String(s)) => s.clone(),
        (_, SettingValue::Int(n)) => n.to_string(),
        (_, SettingValue::Bool(b)) => b.to_string(),
    }
}

fn kind_name(kind: &SettingKind) -> &'static str {
    match kind {
        SettingKind::Bool => "bool",
        SettingKind::String => "string",
        SettingKind::StringList => "string_list",
        SettingKind::Int { .. } => "int",
        SettingKind::Enum { .. } => "enum",
        SettingKind::Keymap { .. } => "keymap",
    }
}

fn collect_schemas() -> Vec<PluginSpec> {
    crate::MODULES
        .iter()
        .filter_map(|entry| entry.schema.map(|f| f()))
        .collect()
}

fn ui_is_open(lua: &Lua) -> bool {
    ensure_state(lua);
    let ui_opt = lua
        .app_data_ref::<SettingsUiState>()
        .expect("SettingsUiState present")
        .ui
        .clone();
    let Some(ui) = ui_opt else {
        return false;
    };
    ui.get::<LuaFunction>("is_open")
        .and_then(|f| f.call::<bool>(()))
        .unwrap_or(false)
}

fn make_hl(lua: &Lua, line: i64, col_start: i64, col_end: i64, group: &str) -> LuaResult<LuaTable> {
    let hl = lua.create_table_with_capacity(0, 4)?;
    hl.set("line", line)?;
    hl.set("col_start", col_start)?;
    hl.set("col_end", col_end)?;
    hl.set("group", group)?;
    Ok(hl)
}

fn set_pane_lines(
    ui: &LuaTable,
    side: &str,
    lines: Vec<String>,
    hls: Option<LuaTable>,
) -> LuaResult<()> {
    let set_lines: LuaFunction = ui.get("set_lines")?;
    set_lines.call((side, lines, hls))
}

fn current_entry(lua: &Lua) -> LuaResult<Option<Entry>> {
    if !ui_is_open(lua) {
        return Ok(None);
    }
    let ui = lua
        .app_data_ref::<SettingsUiState>()
        .expect("SettingsUiState present")
        .ui
        .clone()
        .expect("open");
    let left_win: i64 = ui.get("left_win")?;
    let (line, _) = nvim::api(lua)?.win_get_cursor(left_win)?;
    let st = lua
        .app_data_ref::<SettingsUiState>()
        .expect("SettingsUiState present");
    Ok(st
        .entries
        .get((line - 1).max(0) as usize)
        .and_then(Clone::clone))
}

fn render_right(lua: &Lua) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }
    let ui = lua
        .app_data_ref::<SettingsUiState>()
        .expect("SettingsUiState present")
        .ui
        .clone()
        .expect("open");
    let entry = current_entry(lua)?;

    let mut lines: Vec<String> = Vec::new();
    let hls = lua.create_table()?;
    let mut hl_idx = 1;

    let mut add_line = |text: String, group: Option<&str>| -> LuaResult<()> {
        let row = lines.len() as i64;
        let len = text.len() as i64;
        lines.push(text);
        if let Some(g) = group {
            if len > 0 {
                hls.set(hl_idx, make_hl(lua, row, 0, len, g)?)?;
                hl_idx += 1;
            }
        }
        Ok(())
    };

    match entry {
        None => {
            add_line("No setting selected.".into(), Some("Comment"))?;
        }
        Some(Entry::Header { spec }) => {
            add_line(format!("{} ({})", spec.name, spec.id), Some("Title"))?;
            add_line(String::new(), None)?;
            add_line(
                format!("Settings count: {}", spec.settings.len()),
                Some("Comment"),
            )?;
            add_line(String::new(), None)?;
            add_line(
                "Move to an item with j/k to inspect or edit.".into(),
                Some("Comment"),
            )?;
        }
        Some(Entry::Item { spec, item }) => {
            let action_id = format!("{}.{}", spec.id, item.key);
            let value = setting_get(lua, &spec.id, &item.key)?;
            let modified = value != item.default;

            add_line(action_id.clone(), Some("Title"))?;
            add_line(String::new(), None)?;
            add_line(item.label.clone(), Some("Normal"))?;
            if !item.description.is_empty() {
                add_line(item.description.clone(), Some("Comment"))?;
            }
            add_line(String::new(), None)?;

            add_line(
                format!("Type:     {}", kind_name(&item.kind)),
                Some("Identifier"),
            )?;
            match &item.kind {
                SettingKind::Keymap { modes } => {
                    add_line(
                        format!("Modes:    {}", modes.join(", ")),
                        Some("Identifier"),
                    )?;
                }
                SettingKind::Enum { options } => {
                    add_line(
                        format!("Options:  {}", options.join(", ")),
                        Some("Identifier"),
                    )?;
                }
                SettingKind::Int { min, max } => {
                    let min_s = min.map_or("-inf".to_string(), |v| v.to_string());
                    let max_s = max.map_or("+inf".to_string(), |v| v.to_string());
                    add_line(format!("Range:    {min_s} .. {max_s}"), Some("Identifier"))?;
                }
                _ => {}
            }

            let val_group = if modified { "DiagnosticWarn" } else { "String" };
            let status_group = if modified {
                "DiagnosticWarn"
            } else {
                "Comment"
            };
            add_line(
                format!("Current:  {}", format_value(&value, &item.kind)),
                Some(val_group),
            )?;
            add_line(
                format!("Default:  {}", format_value(&item.default, &item.kind)),
                Some("Comment"),
            )?;
            add_line(
                format!(
                    "Status:   {}",
                    if modified { "modified" } else { "default" }
                ),
                Some(status_group),
            )?;

            if matches!(item.kind, SettingKind::Keymap { .. }) {
                let conflicts: Vec<ConflictEntry> = detect_conflicts(lua)?
                    .into_iter()
                    .filter(|c| c.actions.iter().any(|a| a == &action_id))
                    .collect();
                if !conflicts.is_empty() {
                    add_line(String::new(), None)?;
                    add_line("Conflicts:".into(), Some("DiagnosticError"))?;
                    for c in conflicts {
                        add_line(
                            format!("  [{}] {} -> {}", c.mode, c.lhs, c.actions.join(", ")),
                            Some("DiagnosticError"),
                        )?;
                    }
                }
            }
        }
    }

    add_line(String::new(), None)?;
    add_line("────────────────────────────────".into(), Some("Comment"))?;
    add_line(format!("Config: {}", config_path(lua)?), Some("Comment"))?;
    add_line(
        "Keys:   Enter/e edit  r reset  q close".into(),
        Some("Comment"),
    )?;

    set_pane_lines(&ui, "right", lines, Some(hls))
}

fn render_left(lua: &Lua, preserve_cursor: bool) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }
    let ui = lua
        .app_data_ref::<SettingsUiState>()
        .expect("SettingsUiState present")
        .ui
        .clone()
        .expect("open");
    let left_win: i64 = ui.get("left_win")?;
    let prev_line = if preserve_cursor {
        Some(nvim::api(lua)?.win_get_cursor(left_win)?.0)
    } else {
        None
    };

    let schemas = collect_schemas();
    let conflicts = detect_conflicts(lua)?;

    let mut lines: Vec<String> = Vec::new();
    let mut entries: Vec<Option<Entry>> = Vec::new();
    let hls = lua.create_table()?;
    let mut hl_idx = 1;

    for (s_idx, spec) in schemas.iter().enumerate() {
        let header_row = lines.len() as i64;
        let header_text = format!("▾ {}", spec.name);
        hls.set(
            hl_idx,
            make_hl(lua, header_row, 0, header_text.len() as i64, "Title")?,
        )?;
        hl_idx += 1;
        lines.push(header_text);
        entries.push(Some(Entry::Header { spec: spec.clone() }));

        for item in &spec.settings {
            let value = setting_get(lua, &spec.id, &item.key)?;
            let modified = value != item.default;
            let marker = if modified { "*" } else { " " };
            let val_str = format_value(&value, &item.kind);
            let action_id = format!("{}.{}", spec.id, item.key);
            let has_conflict = matches!(item.kind, SettingKind::Keymap { .. })
                && conflicts
                    .iter()
                    .any(|c| c.actions.iter().any(|a| a == &action_id));

            let prefix = format!("  {marker} {:<22} ", item.label);
            let row_text = format!("{prefix}{val_str}");
            let row_idx = lines.len() as i64;

            if modified {
                hls.set(hl_idx, make_hl(lua, row_idx, 2, 3, "DiagnosticWarn")?)?;
                hl_idx += 1;
            }
            let val_group = if has_conflict {
                "DiagnosticError"
            } else if modified {
                "DiagnosticWarn"
            } else {
                "String"
            };
            hls.set(
                hl_idx,
                make_hl(
                    lua,
                    row_idx,
                    prefix.len() as i64,
                    row_text.len() as i64,
                    val_group,
                )?,
            )?;
            hl_idx += 1;

            lines.push(row_text);
            entries.push(Some(Entry::Item {
                spec: spec.clone(),
                item: item.clone(),
            }));
        }

        if s_idx + 1 < schemas.len() {
            lines.push(String::new());
            entries.push(None);
        }
    }

    if lines.is_empty() {
        lines.push("No configurable plugins registered.".into());
    }

    let line_count = lines.len() as i64;
    let first_item_line = entries
        .iter()
        .position(|e| matches!(e, Some(Entry::Item { .. })))
        .map_or(1, |idx| (idx + 1) as i64);

    lua.app_data_mut::<SettingsUiState>()
        .expect("SettingsUiState present")
        .entries = entries;

    set_pane_lines(&ui, "left", lines, Some(hls))?;

    let target_line = match prev_line {
        Some(l) if l >= 1 && l <= line_count => l,
        _ => first_item_line,
    };
    nvim::api(lua)?.win_set_cursor(lua, left_win, target_line, 0)?;
    render_right(lua)
}

fn parse_csv_list(input: &str) -> Vec<String> {
    input
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn edit_current_inner(lua: &Lua) -> LuaResult<()> {
    let Some(Entry::Item { spec, item }) = current_entry(lua)? else {
        return Ok(());
    };
    let current = setting_get(lua, &spec.id, &item.key)?;
    let full_id = format!("{}.{}", spec.id, item.key);
    let plugin_id = spec.id;
    let key = item.key;

    match item.kind {
        SettingKind::Bool => {
            let cur_bool = matches!(current, SettingValue::Bool(true));
            setting_set(lua, &plugin_id, &key, &SettingValue::Bool(!cur_bool))?;
            render_left(lua, true)
        }
        SettingKind::Enum { options } => {
            let opts = lua.create_table_with_capacity(0, 1)?;
            opts.set("prompt", format!("{full_id}:"))?;
            let cb = lua.create_function(move |lua, choice: Option<String>| {
                if let Some(c) = choice {
                    setting_set(lua, &plugin_id, &key, &SettingValue::String(c))?;
                    render_left(lua, true)?;
                }
                Ok(())
            })?;
            nvim::api(lua)?.ui_select(options, &opts, cb)
        }
        SettingKind::String => {
            let opts = lua.create_table_with_capacity(0, 2)?;
            opts.set("prompt", format!("{full_id}: "))?;
            opts.set("default", format_value(&current, &item.kind))?;
            let cb = lua.create_function(move |lua, input: Option<String>| {
                if let Some(s) = input {
                    setting_set(lua, &plugin_id, &key, &SettingValue::String(s))?;
                    render_left(lua, true)?;
                }
                Ok(())
            })?;
            nvim::api(lua)?.ui_input(&opts, cb)
        }
        SettingKind::Int { min, max } => {
            let opts = lua.create_table_with_capacity(0, 2)?;
            opts.set("prompt", format!("{full_id}: "))?;
            opts.set("default", format_value(&current, &item.kind))?;
            let cb = lua.create_function(move |lua, input: Option<String>| {
                let Some(raw) = input else {
                    return Ok(());
                };
                let Ok(num) = raw.trim().parse::<i64>() else {
                    return nvim::api(lua)?.notify_warn("nvim_core: expected an integer value");
                };
                if let Some(lo) = min {
                    if num < lo {
                        return nvim::api(lua)?
                            .notify_warn(&format!("nvim_core: value must be >= {lo}"));
                    }
                }
                if let Some(hi) = max {
                    if num > hi {
                        return nvim::api(lua)?
                            .notify_warn(&format!("nvim_core: value must be <= {hi}"));
                    }
                }
                setting_set(lua, &plugin_id, &key, &SettingValue::Int(num))?;
                render_left(lua, true)
            })?;
            nvim::api(lua)?.ui_input(&opts, cb)
        }
        SettingKind::Keymap { .. } => {
            let mut default_str = format_value(&current, &item.kind);
            if default_str == "(unbound)" {
                default_str.clear();
            }
            let opts = lua.create_table_with_capacity(0, 2)?;
            opts.set("prompt", format!("{full_id} (comma-separated): "))?;
            opts.set("default", default_str)?;
            let cb = lua.create_function(move |lua, input: Option<String>| {
                if let Some(raw) = input {
                    setting_set(
                        lua,
                        &plugin_id,
                        &key,
                        &SettingValue::StringList(parse_csv_list(&raw)),
                    )?;
                    render_left(lua, true)?;
                }
                Ok(())
            })?;
            nvim::api(lua)?.ui_input(&opts, cb)
        }
        SettingKind::StringList => {
            let opts = lua.create_table_with_capacity(0, 2)?;
            opts.set("prompt", format!("{full_id} (comma-separated): "))?;
            opts.set("default", format_value(&current, &item.kind))?;
            let cb = lua.create_function(move |lua, input: Option<String>| {
                if let Some(raw) = input {
                    setting_set(
                        lua,
                        &plugin_id,
                        &key,
                        &SettingValue::StringList(parse_csv_list(&raw)),
                    )?;
                    render_left(lua, true)?;
                }
                Ok(())
            })?;
            nvim::api(lua)?.ui_input(&opts, cb)
        }
    }
}

fn reset_current_inner(lua: &Lua) -> LuaResult<()> {
    let Some(Entry::Item { spec, item }) = current_entry(lua)? else {
        return Ok(());
    };
    setting_set(lua, &spec.id, &item.key, &item.default)?;
    render_left(lua, true)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let ui_opt = {
        let mut st = lua
            .app_data_mut::<SettingsUiState>()
            .expect("SettingsUiState present");
        st.entries.clear();
        st.ui.take()
    };
    if let Some(ui) = ui_opt {
        if let Ok(close_fn) = ui.get::<LuaFunction>("close") {
            let _ = close_fn.call::<()>(());
        }
    }
    Ok(())
}

fn open_inner(lua: &Lua) -> LuaResult<()> {
    if ui_is_open(lua) {
        let ui = lua
            .app_data_ref::<SettingsUiState>()
            .expect("SettingsUiState present")
            .ui
            .clone()
            .expect("open");
        let left_win: i64 = ui.get("left_win")?;
        return nvim::api(lua)?.set_current_win(left_win);
    }

    let sf_opts = lua.create_table_with_capacity(0, 3)?;
    sf_opts.set("left_title", "Settings")?;
    sf_opts.set("right_title", "Details")?;
    sf_opts.set(
        "on_close",
        lua.create_function(|lua, ()| {
            let mut st = lua
                .app_data_mut::<SettingsUiState>()
                .expect("SettingsUiState present");
            st.ui = None;
            st.entries.clear();
            Ok(())
        })?,
    )?;

    let ui = split_float::open(lua, Some(sf_opts))?;
    let buf: i64 = ui.get("left_buf")?;

    let api = nvim::api(lua)?;
    let map_opts = lua.create_table_with_capacity(0, 3)?;
    map_opts.set("buffer", buf)?;
    map_opts.set("nowait", true)?;
    map_opts.set("silent", true)?;

    api.keymap_set(
        "n",
        "q",
        lua.create_function(|lua, ()| close_inner(lua))?,
        &map_opts,
    )?;
    api.keymap_set(
        "n",
        "<Esc>",
        lua.create_function(|lua, ()| close_inner(lua))?,
        &map_opts,
    )?;
    api.keymap_set(
        "n",
        "<CR>",
        lua.create_function(|lua, ()| edit_current_inner(lua))?,
        &map_opts,
    )?;
    api.keymap_set(
        "n",
        "e",
        lua.create_function(|lua, ()| edit_current_inner(lua))?,
        &map_opts,
    )?;
    api.keymap_set(
        "n",
        "r",
        lua.create_function(|lua, ()| reset_current_inner(lua))?,
        &map_opts,
    )?;

    let cursor_opts = lua.create_table_with_capacity(0, 2)?;
    cursor_opts.set("buffer", buf)?;
    cursor_opts.set(
        "callback",
        lua.create_function(|lua, ()| render_right(lua))?,
    )?;
    api.create_autocmd("CursorMoved", &cursor_opts)?;

    lua.app_data_mut::<SettingsUiState>()
        .expect("SettingsUiState present")
        .ui = Some(ui);
    render_left(lua, false)
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "edit_current",
        lua.create_function(|lua, ()| edit_current_inner(lua))?,
    )?;
    tbl.set(
        "reset_current",
        lua.create_function(|lua, ()| reset_current_inner(lua))?,
    )?;
    tbl.set("close", lua.create_function(|lua, ()| close_inner(lua))?)?;
    tbl.set("open", lua.create_function(|lua, ()| open_inner(lua))?)?;
    tbl.set(
        "toggle",
        lua.create_function(|lua, ()| {
            if ui_is_open(lua) {
                close_inner(lua)
            } else {
                open_inner(lua)
            }
        })?,
    )?;
    Ok(tbl)
}
