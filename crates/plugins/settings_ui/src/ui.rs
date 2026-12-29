//! Schema-driven dual-pane Settings UI implemented in Rust via `crate::nvim::NvimApi`.

use std::collections::HashSet;

use mlua::prelude::*;
use nvim_core_types::{
    render::{Span, StyledLine},
    settings::{PluginSpec, SettingItem, SettingKind, SettingValue},
};
use nvim_sdk::nvim;
use nvim_ui::{
    builder::{MountedView, View, ViewLayout},
    components::{
        Input, InputOpts, KeymapCapture, KeymapCaptureOpts, ListEditor, ListEditorOpts, Menu,
        MenuOpts, MultiSelect, MultiSelectItem, MultiSelectOpts, NumberPicker, NumberPickerOpts,
        PreviewOpts, viewport_rect,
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
    filter: String,
    collapsed: HashSet<String>,
    closing: bool,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        Self {
            view: None,
            entries: Vec::new(),
            filter: String::new(),
            collapsed: HashSet::new(),
            closing: false,
        }
    }
}

fn item_matches_filter(spec: &PluginSpec, item: &SettingItem, query_lower: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    spec.name.to_lowercase().contains(query_lower)
        || spec.id.to_lowercase().contains(query_lower)
        || item.label.to_lowercase().contains(query_lower)
        || item.key.to_lowercase().contains(query_lower)
        || item.description.to_lowercase().contains(query_lower)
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
                    .filter(|c| {
                        c.actions
                            .iter()
                            .any(|a| a == &action_id || a.starts_with(&format!("{action_id} (")))
                    })
                    .collect();
                if !conflicts.is_empty() {
                    add_line(String::new(), None);
                    add_line("Conflicts:".into(), Some("DiagnosticError"));
                    for c in conflicts {
                        let hl = match c.severity {
                            nvim_sdk::settings::ConflictSeverity::Error => "DiagnosticError",
                            nvim_sdk::settings::ConflictSeverity::Warn => "DiagnosticWarn",
                        };
                        add_line(
                            format!(
                                "  [{}] {} -> {} ({})",
                                c.mode,
                                c.lhs,
                                c.actions.join(", "),
                                c.kind.as_str()
                            ),
                            Some(hl),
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
        "Keys:   Enter/e edit/fold  / search  zM/zR fold  r reset  q close".into(),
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
    let (filter_raw, collapsed) = {
        let st = nvim::state_ref::<SettingsUiState>(lua)?;
        (st.filter.clone(), st.collapsed.clone())
    };
    let query_lower = filter_raw.trim().to_lowercase();
    let filtering = !query_lower.is_empty();

    let mut lines: Vec<StyledLine> = Vec::new();
    let mut entries: Vec<Option<Entry>> = Vec::new();

    if filtering {
        lines.push(
            StyledLine::styled("Filter: ", "Comment")
                .push_styled(filter_raw.trim().to_string(), "Search"),
        );
        entries.push(None);
    }

    let mut rendered_groups = 0usize;
    for spec in &schemas {
        let visible_items: Vec<&SettingItem> = spec
            .settings
            .iter()
            .filter(|item| {
                nvim_sdk::settings::is_visible(lua, &spec.id, &item.key)
                    && item_matches_filter(spec, item, &query_lower)
            })
            .collect();
        if filtering && visible_items.is_empty() {
            continue;
        }
        if rendered_groups > 0 {
            lines.push(StyledLine::empty());
            entries.push(None);
        }
        rendered_groups += 1;

        let is_collapsed = !filtering && collapsed.contains(&spec.id);
        let arrow = if is_collapsed { "▸" } else { "▾" };
        let header_text = if is_collapsed {
            format!("{arrow} {} ({})", spec.name, visible_items.len())
        } else {
            format!("{arrow} {}", spec.name)
        };
        lines.push(StyledLine::styled(header_text, "Title"));
        entries.push(Some(Entry::Header { spec: spec.clone() }));

        if is_collapsed {
            continue;
        }

        for item in visible_items {
            let value = setting_get(lua, &spec.id, &item.key)?;
            let modified = value != item.default;
            let val_str = format_value(&value, &item.kind);
            let action_id = format!("{}.{}", spec.id, item.key);
            let conflict_level = if matches!(item.kind, SettingKind::Keymap { .. }) {
                let mut level: Option<nvim_sdk::settings::ConflictSeverity> = None;
                for c in &conflicts {
                    let hit = c
                        .actions
                        .iter()
                        .any(|a| a == &action_id || a.starts_with(&format!("{action_id} (")));
                    if hit {
                        level = match level {
                            Some(nvim_sdk::settings::ConflictSeverity::Error) => {
                                Some(nvim_sdk::settings::ConflictSeverity::Error)
                            }
                            _ => Some(c.severity),
                        };
                    }
                }
                level
            } else {
                None
            };

            let val_group = match conflict_level {
                Some(nvim_sdk::settings::ConflictSeverity::Error) => "DiagnosticError",
                Some(nvim_sdk::settings::ConflictSeverity::Warn) => "DiagnosticWarn",
                None if modified => "DiagnosticWarn",
                None => "String",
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
    }

    if lines.is_empty() {
        lines.push(StyledLine::plain("No configurable plugins registered."));
    } else if filtering && rendered_groups == 0 {
        lines.push(StyledLine::styled("  No matching settings.", "Comment"));
        entries.push(None);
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

fn toggle_fold_current(lua: &Lua) -> LuaResult<()> {
    let plugin_id = match current_entry(lua)? {
        Some(Entry::Header { spec }) | Some(Entry::Item { spec, .. }) => spec.id,
        None => return Ok(()),
    };
    {
        let mut st = nvim::state_mut::<SettingsUiState>(lua)?;
        if !st.collapsed.remove(&plugin_id) {
            st.collapsed.insert(plugin_id);
        }
    }
    render_left(lua, true)
}

fn fold_all(lua: &Lua, collapse: bool) -> LuaResult<()> {
    let schemas = collect_schemas(lua);
    {
        let mut st = nvim::state_mut::<SettingsUiState>(lua)?;
        st.collapsed.clear();
        if collapse {
            for spec in schemas {
                st.collapsed.insert(spec.id);
            }
        }
    }
    render_left(lua, false)
}

fn search_inner(lua: &Lua) -> LuaResult<()> {
    let current = nvim::state_ref::<SettingsUiState>(lua)?.filter.clone();
    let cb = lua.create_function(|lua, query: String| {
        nvim::state_mut::<SettingsUiState>(lua)?.filter = query;
        render_left(lua, false)
    })?;
    let _ = Input::prompt(
        lua,
        InputOpts::default()
            .with_title("Filter settings (empty clears)")
            .with_default(current),
        cb,
    )?;
    Ok(())
}

fn edit_current_inner(lua: &Lua) -> LuaResult<()> {
    let entry = current_entry(lua)?;
    if matches!(entry, Some(Entry::Header { .. })) {
        return toggle_fold_current(lua);
    }
    let Some(Entry::Item { spec, item }) = entry else {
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
            let cur_str = match current {
                SettingValue::String(ref s) => Some(s.as_str()),
                _ => None,
            };
            let cb = lua.create_function(move |lua, choice: String| {
                setting_set(lua, &plugin_id, &key, &SettingValue::String(choice))?;
                render_left(lua, true)
            })?;
            let _ = Menu::select(
                lua,
                options,
                cur_str,
                MenuOpts::default().with_title(full_id),
                cb,
            )?;
            Ok(())
        }
        SettingKind::String => {
            let cb = lua.create_function(move |lua, s: String| {
                setting_set(lua, &plugin_id, &key, &SettingValue::String(s))?;
                render_left(lua, true)
            })?;
            let _ = Input::prompt(
                lua,
                InputOpts::default()
                    .with_title(full_id)
                    .with_default(format_value(&current, &item.kind)),
                cb,
            )?;
            Ok(())
        }
        SettingKind::Int { min, max } => {
            let cur_num = match current {
                SettingValue::Int(n) => n,
                _ => min.unwrap_or(0),
            };
            let cb = lua.create_function(move |lua, num: i64| {
                setting_set(lua, &plugin_id, &key, &SettingValue::Int(num))?;
                render_left(lua, true)
            })?;
            let _ = NumberPicker::open(
                lua,
                NumberPickerOpts::default()
                    .with_title(full_id)
                    .with_value(cur_num)
                    .with_bounds(min, max),
                cb,
            )?;
            Ok(())
        }
        SettingKind::Keymap { modes } => {
            let cur_keys = match current {
                SettingValue::StringList(list) => list,
                SettingValue::String(s) if !s.is_empty() => vec![s],
                _ => Vec::new(),
            };
            let check_action_id = full_id.clone();
            let on_check = lua.create_function(move |lua, chord: String| {
                let hits = nvim_sdk::settings::check_keymap_conflicts(
                    lua,
                    &check_action_id,
                    &modes,
                    &chord,
                );
                let out = lua.create_table_with_capacity(hits.len(), 0)?;
                for (idx, c) in hits.into_iter().enumerate() {
                    let hl = match c.severity {
                        nvim_sdk::settings::ConflictSeverity::Error => "DiagnosticError",
                        nvim_sdk::settings::ConflictSeverity::Warn => "DiagnosticWarn",
                    };
                    let row = lua.create_table_with_capacity(0, 2)?;
                    row.set(
                        "text",
                        format!(
                            "⚠ [{}] {} ({})",
                            c.mode,
                            c.actions.join(", "),
                            c.kind.as_str()
                        ),
                    )?;
                    row.set("hl", hl)?;
                    out.set(idx + 1, row)?;
                }
                Ok(out)
            })?;
            let cb = lua.create_function(move |lua, keys: Vec<String>| {
                setting_set(lua, &plugin_id, &key, &SettingValue::StringList(keys))?;
                render_left(lua, true)
            })?;
            let _ = KeymapCapture::open(
                lua,
                KeymapCaptureOpts::default()
                    .with_title(full_id)
                    .with_current(cur_keys)
                    .with_on_check(on_check),
                cb,
            )?;
            Ok(())
        }
        SettingKind::StringList => {
            if let Some(options) = nvim_sdk::settings::get_options(lua, &plugin_id, &key) {
                let candidates = build_multi_select_items(&options, &current);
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
            let cur_items = match current {
                SettingValue::StringList(list) => list,
                SettingValue::String(s) if !s.is_empty() => vec![s],
                _ => Vec::new(),
            };
            let cb = lua.create_function(move |lua, updated: Vec<String>| {
                setting_set(lua, &plugin_id, &key, &SettingValue::StringList(updated))?;
                render_left(lua, true)
            })?;
            let _ = ListEditor::open(
                lua,
                ListEditorOpts::default()
                    .with_title(full_id)
                    .with_items(cur_items),
                cb,
            )?;
            Ok(())
        }
    }
}

fn build_multi_select_items(options: &[String], current: &SettingValue) -> Vec<MultiSelectItem> {
    let selected_ids: Vec<String> = match current {
        SettingValue::StringList(list) => list.clone(),
        _ => Vec::new(),
    };
    let mut items = Vec::with_capacity(options.len());
    // Place currently selected items first in their saved order.
    for id in &selected_ids {
        if options.iter().any(|opt| opt == id) {
            items.push(MultiSelectItem::new(id, id, true));
        }
    }
    for opt in options {
        if !selected_ids.iter().any(|id| id == opt) {
            items.push(MultiSelectItem::new(opt, opt, false));
        }
    }
    items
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
            lua.create_function(|lua, ()| {
                let has_filter = !nvim::state_ref::<SettingsUiState>(lua)?
                    .filter
                    .trim()
                    .is_empty();
                if has_filter {
                    nvim::state_mut::<SettingsUiState>(lua)?.filter.clear();
                    render_left(lua, false)
                } else {
                    close_inner(lua)
                }
            })?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "/",
            lua.create_function(|lua, ()| search_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "za",
            lua.create_function(|lua, ()| toggle_fold_current(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "zM",
            lua.create_function(|lua, ()| fold_all(lua, true))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "zR",
            lua.create_function(|lua, ()| fold_all(lua, false))?,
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

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    if mounted_view(lua).is_some() {
        close_inner(lua)
    } else {
        open_inner(lua)
    }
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
    tbl.set("toggle", lua.create_function(|lua, ()| toggle(lua))?)?;
    Ok(tbl)
}
