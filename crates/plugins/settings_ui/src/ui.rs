//! Schema-driven dual-pane Settings UI implemented in Rust via `crate::nvim::NvimApi`.

use mlua::prelude::*;
use nvim_core_types::{
    dock::DockItemKind,
    render::{Span, StyledLine},
    settings::{PluginSpec, SettingItem, SettingKind, SettingValue},
};
use nvim_sdk::nvim;
use nvim_ui::{
    builder::{MountedView, View, ViewLayout},
    components::{
        MenuOpts, MultiSelect, MultiSelectItem, MultiSelectOpts, PreviewOpts, viewport_rect,
    },
    layout::{Size, WinRect},
    renderer::PaneView,
};

const PANE_LIST: &str = "list";
const PANE_DETAILS: &str = "details";

#[derive(Clone)]
enum Entry {
    Header { spec: PluginSpec },
    Item { spec: PluginSpec, item: SettingItem },
}

struct SettingsUiState {
    view: Option<MountedView>,
    entries: Vec<Option<Entry>>,
    closing: bool,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            view: None,
            entries: Vec::new(),
            closing: false,
        }
    }
}

fn compute_area(lua: &Lua) -> LuaResult<WinRect> {
    let vp = viewport_rect(lua)?;
    let area = WinRect::centered(vp.width, vp.height.max(10), 0.8, 0.7);
    Ok(WinRect {
        row: area.row,
        col: area.col,
        width: area.width.max(40),
        height: area.height.max(10),
    })
}

fn setting_get(lua: &Lua, plugin_id: &str, key: &str) -> LuaResult<SettingValue> {
    Ok(nvim_sdk::settings::get_value(lua, plugin_id, key)
        .unwrap_or_else(|| SettingValue::String(String::new())))
}

fn setting_set(lua: &Lua, plugin_id: &str, key: &str, value: &SettingValue) -> LuaResult<()> {
    nvim_sdk::settings::set_value(lua, plugin_id, key, value.clone(), true)
}

fn config_path(lua: &Lua) -> LuaResult<String> {
    nvim_sdk::settings::config_path_str(lua)
}

fn detect_conflicts(lua: &Lua) -> LuaResult<Vec<nvim_sdk::settings::ConflictEntry>> {
    Ok(nvim_sdk::settings::detect_conflicts_raw(lua))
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

fn collect_schemas(lua: &Lua) -> Vec<PluginSpec> {
    nvim_sdk::settings::collect_schemas(lua)
}

fn mounted_view(lua: &Lua) -> Option<MountedView> {
    let st = nvim::state_ref::<SettingsUiState>(lua).ok()?;
    let view = st.view.clone()?;
    drop(st);
    view.is_open(lua).then_some(view)
}

fn current_entry(lua: &Lua) -> LuaResult<Option<Entry>> {
    let Some(view) = mounted_view(lua) else {
        return Ok(None);
    };
    let Some(menu) = view.menu(PANE_LIST) else {
        return Ok(None);
    };
    let row = menu.selected_row(lua)?;
    let st = nvim::state_ref::<SettingsUiState>(lua)?;
    Ok(row
        .checked_sub(1)
        .and_then(|idx| st.entries.get(idx).and_then(Clone::clone)))
}

fn render_right(lua: &Lua) -> LuaResult<()> {
    let Some(view) = mounted_view(lua) else {
        return Ok(());
    };
    let Some(preview) = view.preview(PANE_DETAILS) else {
        return Ok(());
    };
    let entry = current_entry(lua)?;

    let mut lines: Vec<StyledLine> = Vec::new();
    let mut add_line = |text: String, group: Option<&'static str>| {
        if let Some(g) = group {
            lines.push(StyledLine::styled(text, g));
        } else {
            lines.push(StyledLine::plain(text));
        }
    };

    match entry {
        None => {
            add_line("No setting selected.".into(), Some("Comment"));
        }
        Some(Entry::Header { spec }) => {
            add_line(format!("{} ({})", spec.name, spec.id), Some("Title"));
            add_line(String::new(), None);
            add_line(
                format!("Settings count: {}", spec.settings.len()),
                Some("Comment"),
            );
            add_line(String::new(), None);
            add_line(
                "Move to an item with j/k to inspect or edit.".into(),
                Some("Comment"),
            );
        }
        Some(Entry::Item { spec, item }) => {
            let action_id = format!("{}.{}", spec.id, item.key);
            let value = setting_get(lua, &spec.id, &item.key)?;
            let modified = value != item.default;

            add_line(action_id.clone(), Some("Title"));
            add_line(String::new(), None);
            add_line(item.label.clone(), Some("Normal"));
            if !item.description.is_empty() {
                add_line(item.description.clone(), Some("Comment"));
            }
            add_line(String::new(), None);

            add_line(
                format!("Type:     {}", kind_name(&item.kind)),
                Some("Identifier"),
            );
            match &item.kind {
                SettingKind::Keymap { modes } => {
                    add_line(
                        format!("Modes:    {}", modes.join(", ")),
                        Some("Identifier"),
                    );
                }
                SettingKind::Enum { options } => {
                    add_line(
                        format!("Options:  {}", options.join(", ")),
                        Some("Identifier"),
                    );
                }
                SettingKind::Int { min, max } => {
                    let min_s = min.map_or("-inf".to_string(), |v| v.to_string());
                    let max_s = max.map_or("+inf".to_string(), |v| v.to_string());
                    add_line(format!("Range:    {min_s} .. {max_s}"), Some("Identifier"));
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
            );
            add_line(
                format!("Default:  {}", format_value(&item.default, &item.kind)),
                Some("Comment"),
            );
            add_line(
                format!(
                    "Status:   {}",
                    if modified { "modified" } else { "default" }
                ),
                Some(status_group),
            );

            if matches!(item.kind, SettingKind::Keymap { .. }) {
                let conflicts: Vec<nvim_sdk::settings::ConflictEntry> = detect_conflicts(lua)?
                    .into_iter()
                    .filter(|c| c.actions.iter().any(|a| a == &action_id))
                    .collect();
                if !conflicts.is_empty() {
                    add_line(String::new(), None);
                    add_line("Conflicts:".into(), Some("DiagnosticError"));
                    for c in conflicts {
                        add_line(
                            format!("  [{}] {} -> {}", c.mode, c.lhs, c.actions.join(", ")),
                            Some("DiagnosticError"),
                        );
                    }
                }
            }
        }
    }

    add_line(String::new(), None);
    add_line("────────────────────────────────".into(), Some("Comment"));
    add_line(format!("Config: {}", config_path(lua)?), Some("Comment"));
    add_line(
        "Keys:   Enter/e edit  r reset  q close".into(),
        Some("Comment"),
    );

    preview.set_view(lua, &PaneView::from_lines(lines))
}

fn render_left(lua: &Lua, preserve_cursor: bool) -> LuaResult<()> {
    let Some(view) = mounted_view(lua) else {
        return Ok(());
    };
    let Some(menu) = view.menu(PANE_LIST) else {
        return Ok(());
    };
    let prev_line = if preserve_cursor {
        Some(menu.selected_row(lua)?)
    } else {
        None
    };

    let schemas = collect_schemas(lua);
    let conflicts = detect_conflicts(lua)?;

    let mut lines: Vec<StyledLine> = Vec::new();
    let mut entries: Vec<Option<Entry>> = Vec::new();

    for (s_idx, spec) in schemas.iter().enumerate() {
        lines.push(StyledLine::styled(format!("▾ {}", spec.name), "Title"));
        entries.push(Some(Entry::Header { spec: spec.clone() }));

        for item in &spec.settings {
            let value = setting_get(lua, &spec.id, &item.key)?;
            let modified = value != item.default;
            let val_str = format_value(&value, &item.kind);
            let action_id = format!("{}.{}", spec.id, item.key);
            let has_conflict = matches!(item.kind, SettingKind::Keymap { .. })
                && conflicts
                    .iter()
                    .any(|c| c.actions.iter().any(|a| a == &action_id));

            let val_group = if has_conflict {
                "DiagnosticError"
            } else if modified {
                "DiagnosticWarn"
            } else {
                "String"
            };
            let marker = if modified {
                Span::styled("*", "DiagnosticWarn")
            } else {
                Span::plain(" ")
            };
            lines.push(
                StyledLine::plain("  ")
                    .push(marker)
                    .push_plain(format!(" {:<22} ", item.label))
                    .push_styled(val_str, val_group),
            );
            entries.push(Some(Entry::Item {
                spec: spec.clone(),
                item: item.clone(),
            }));
        }

        if s_idx + 1 < schemas.len() {
            lines.push(StyledLine::empty());
            entries.push(None);
        }
    }

    if lines.is_empty() {
        lines.push(StyledLine::plain("No configurable plugins registered."));
    }

    let line_count = lines.len();
    let first_item_line = entries
        .iter()
        .position(|e| matches!(e, Some(Entry::Item { .. })))
        .map_or(1, |idx| idx + 1);

    nvim::state_mut::<SettingsUiState>(lua)?.entries = entries;

    let target_line = match prev_line {
        Some(l) if l >= 1 && l <= line_count => l,
        _ => first_item_line,
    };
    menu.set_items(lua, lines, Some(target_line))?;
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
            if let Some(candidates) = dock_candidates(lua, &plugin_id, &key, &current)? {
                let cb = lua.create_function(move |lua, selected: Vec<String>| {
                    setting_set(lua, &plugin_id, &key, &SettingValue::StringList(selected))?;
                    render_left(lua, true)
                })?;
                MultiSelect::open(
                    lua,
                    candidates,
                    MultiSelectOpts::default().with_title(full_id),
                    cb,
                )?;
                return Ok(());
            }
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

fn dock_candidates(
    lua: &Lua,
    plugin_id: &str,
    key: &str,
    current: &SettingValue,
) -> LuaResult<Option<Vec<MultiSelectItem>>> {
    if plugin_id != "dock" {
        return Ok(None);
    }
    let kind_filter = match key {
        "left_items" | "right_items" => DockItemKind::Action,
        "info_left_items" | "info_right_items" => DockItemKind::Info,
        _ => return Ok(None),
    };
    let selected_ids: Vec<String> = match current {
        SettingValue::StringList(list) => list.clone(),
        _ => Vec::new(),
    };
    let registry = nvim_sdk::dock::items(lua)?;
    let mut items = Vec::new();
    // Place currently selected items first in their saved order.
    for id in &selected_ids {
        if let Some(spec) = registry
            .iter()
            .find(|s| s.kind == kind_filter && s.id == id.as_str())
        {
            items.push(MultiSelectItem::new(spec.id, spec.id, true));
        }
    }
    for spec in &registry {
        if spec.kind == kind_filter && !selected_ids.iter().any(|id| id == spec.id) {
            items.push(MultiSelectItem::new(spec.id, spec.id, false));
        }
    }
    Ok(Some(items))
}

fn reset_current_inner(lua: &Lua) -> LuaResult<()> {
    let Some(Entry::Item { spec, item }) = current_entry(lua)? else {
        return Ok(());
    };
    setting_set(lua, &spec.id, &item.key, &item.default)?;
    render_left(lua, true)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    let view = {
        let mut st = nvim::state_mut::<SettingsUiState>(lua)?;
        if st.closing {
            return Ok(());
        }
        st.closing = true;
        st.entries.clear();
        st.view.take()
    };
    if let Some(v) = view {
        v.close(lua)?;
    }
    nvim::state_mut::<SettingsUiState>(lua)?.closing = false;
    Ok(())
}

fn open_inner(lua: &Lua) -> LuaResult<()> {
    if let Some(view) = mounted_view(lua) {
        if let Some(menu) = view.menu(PANE_LIST) {
            menu.focus(lua)?;
        }
        return Ok(());
    }

    let view = ViewLayout::horizontal(2)
        .child(
            Size::Percent(0.52),
            View::menu(
                PANE_LIST,
                MenuOpts::default().with_title("Settings").focus(true),
            ),
        )
        .child(
            Size::Fill,
            View::preview(PANE_DETAILS, PreviewOpts::default().with_title("Details")),
        )
        .mount(
            lua,
            "NvimCoreSettingsUi",
            compute_area,
            lua.create_function(|lua, ()| close_inner(lua))?,
        )?;

    if let Some(menu) = view.menu(PANE_LIST) {
        menu.bind_keymap(
            lua,
            "n",
            "q",
            lua.create_function(|lua, ()| close_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "<Esc>",
            lua.create_function(|lua, ()| close_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "<CR>",
            lua.create_function(|lua, ()| edit_current_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "e",
            lua.create_function(|lua, ()| edit_current_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "r",
            lua.create_function(|lua, ()| reset_current_inner(lua))?,
        )?;

        let cursor_opts = lua.create_table_with_capacity(0, 3)?;
        cursor_opts.set("group", view.augroup)?;
        cursor_opts.set("buffer", menu.popup().buf)?;
        cursor_opts.set(
            "callback",
            lua.create_function(|lua, ()| render_right(lua))?,
        )?;
        nvim::api(lua)?.create_autocmd("CursorMoved", &cursor_opts)?;
        menu.focus(lua)?;
    }

    nvim::state_mut::<SettingsUiState>(lua)?.view = Some(view);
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
            if mounted_view(lua).is_some() {
                close_inner(lua)
            } else {
                open_inner(lua)
            }
        })?,
    )?;
    Ok(tbl)
}
