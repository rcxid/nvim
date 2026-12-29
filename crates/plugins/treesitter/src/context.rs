//! Sticky scroll code context popup (`nvim-treesitter-context` style) for `treesitter`.

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};

use crate::TreesitterPlugin;

#[derive(Default)]
struct ContextState {
    win: Option<i64>,
    buf: Option<i64>,
    setup_done: bool,
}

const SCOPE_NODE_TYPES: &[&str] = &[
    "function_item",
    "function_definition",
    "function_declaration",
    "method_definition",
    "impl_item",
    "struct_item",
    "enum_item",
    "trait_item",
    "mod_item",
    "class_definition",
    "class_declaration",
    "interface_declaration",
    "if_expression",
    "if_statement",
    "match_expression",
    "for_expression",
    "for_statement",
    "while_expression",
    "while_statement",
    "loop_expression",
    "switch_statement",
];

fn is_scope_type(node_type: &str) -> bool {
    SCOPE_NODE_TYPES.contains(&node_type)
}

fn close_popup(lua: &Lua) -> LuaResult<()> {
    let win = nvim::state_mut::<ContextState>(lua)?.win.take();
    if let Some(w) = win {
        let api = nvim::api(lua)?;
        if api.win_is_valid(w)? {
            let _ = api.win_close(w, true);
        }
    }
    Ok(())
}

fn ensure_buf(lua: &Lua) -> LuaResult<i64> {
    if let Some(b) = nvim::state_ref::<ContextState>(lua)?.buf {
        if nvim::api(lua)?.buf_is_valid(b)? {
            return Ok(b);
        }
    }
    let buf = nvim::api(lua)?.create_buf(false, true)?;
    let api = nvim::api(lua)?;
    let _ = api.set_buf_option(lua, buf, "bufhidden", "hide");
    let _ = api.set_buf_option(lua, buf, "buftype", "nofile");
    let _ = api.set_buf_option(lua, buf, "swapfile", false);
    let _ = api.set_buf_option(lua, buf, "modifiable", false);
    nvim::state_mut::<ContextState>(lua)?.buf = Some(buf);
    Ok(buf)
}

fn define_hl(lua: &Lua) -> LuaResult<()> {
    let spec = lua.create_table_with_capacity(0, 1)?;
    spec.set("link", "CursorLine")?;
    let _ = nvim::api(lua)?.set_hl(0, "NvimCoreTsContext", &spec);
    Ok(())
}

fn collect_context_lines(
    lua: &Lua,
    buf: i64,
    win: i64,
    max_lines: usize,
) -> LuaResult<Vec<String>> {
    let api = nvim::api(lua)?;
    if !api.treesitter_is_active(buf) {
        return Ok(Vec::new());
    }
    let cursor = api.win_get_cursor(win)?;
    let row0 = (cursor.row - 1).max(0);
    let col0 = cursor.col.max(0);
    let top_row1 = api.line("w0").unwrap_or(1).max(1);
    let top_row0 = top_row1 - 1;
    if top_row0 == 0 {
        return Ok(Vec::new());
    }

    let node_val = api.treesitter_get_node(lua, buf, row0, col0)?;
    let mut cur = match node_val {
        LuaValue::UserData(ud) => Some(ud),
        _ => return Ok(Vec::new()),
    };

    let mut rows: Vec<i64> = Vec::new();
    while let Some(node) = cur {
        let node_type: String = node.call_method("type", ()).unwrap_or_default();
        if is_scope_type(&node_type) {
            if let Ok((start_row, _sc, _er, _ec)) =
                node.call_method::<(i64, i64, i64, i64)>("range", ())
            {
                if start_row < top_row0 && !rows.contains(&start_row) {
                    rows.push(start_row);
                }
            }
        }
        cur = match node.call_method::<LuaValue>("parent", ()) {
            Ok(LuaValue::UserData(parent)) => Some(parent),
            _ => None,
        };
    }

    if rows.is_empty() {
        return Ok(Vec::new());
    }
    // `rows` was collected innermost-first; keep outer-to-inner order and cap to `max_lines`.
    rows.sort_unstable();
    let start_idx = rows.len().saturating_sub(max_lines);
    let mut out = Vec::with_capacity(rows.len() - start_idx);
    for r in &rows[start_idx..] {
        if let Ok(lines) = api.buf_get_lines(buf, *r, *r + 1, false) {
            if let Some(first) = lines.into_iter().next() {
                out.push(first);
            }
        }
    }
    Ok(out)
}

pub fn update(lua: &Lua) -> LuaResult<()> {
    let settings = TreesitterPlugin::settings(lua);
    if !settings.get(crate::keys::CONTEXT_ENABLED) {
        return close_popup(lua);
    }
    let max_lines =
        usize::try_from(settings.get(crate::keys::CONTEXT_MAX_LINES).clamp(1, 8)).unwrap_or(3);

    let api = nvim::api(lua)?;
    let win = api.get_current_win()?;
    let buf = api.get_current_buf()?;
    let bt = api
        .get_buf_option_str(lua, buf, "buftype")
        .unwrap_or_default();
    if !bt.is_empty() {
        drop(api);
        return close_popup(lua);
    }
    // Skip floating windows.
    if let Ok(cfg) = api.win_get_config(win) {
        if let Ok(rel) = cfg.get::<String>("relative") {
            if !rel.is_empty() {
                drop(api);
                return close_popup(lua);
            }
        }
    }
    let width = api.win_get_width(win)?.max(1);
    drop(api);

    let lines = collect_context_lines(lua, buf, win, max_lines)?;
    if lines.is_empty() {
        return close_popup(lua);
    }

    let height = i64::try_from(lines.len()).unwrap_or(1).max(1);
    let ctx_buf = ensure_buf(lua)?;
    let api = nvim::api(lua)?;
    let _ = api.set_buf_option(lua, ctx_buf, "modifiable", true);
    api.buf_set_lines(ctx_buf, 0, -1, false, lines)?;
    let _ = api.set_buf_option(lua, ctx_buf, "modifiable", false);

    let cfg = lua.create_table_with_capacity(0, 8)?;
    cfg.set("relative", "win")?;
    cfg.set("win", win)?;
    cfg.set("row", 0)?;
    cfg.set("col", 0)?;
    cfg.set("width", width)?;
    cfg.set("height", height)?;
    cfg.set("focusable", false)?;
    cfg.set("style", "minimal")?;
    cfg.set("zindex", 20)?;

    let existing = nvim::state_ref::<ContextState>(lua)?.win;
    if let Some(ctx_win) = existing {
        if api.win_is_valid(ctx_win)? {
            let _ = api.win_set_config(ctx_win, &cfg);
            return Ok(());
        }
    }
    cfg.set("noautocmd", true)?;
    let ctx_win = api.open_win(ctx_buf, false, &cfg)?;
    let _ = api.set_win_option(lua, ctx_win, "winhl", "Normal:NvimCoreTsContext");
    let _ = api.set_win_option(lua, ctx_win, "wrap", false);
    nvim::state_mut::<ContextState>(lua)?.win = Some(ctx_win);
    Ok(())
}

pub fn setup(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<ContextState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    define_hl(lua)?;
    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreTreesitterContext", true)?;

    let update_opts = lua.create_table_with_capacity(0, 2)?;
    update_opts.set("group", group)?;
    update_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let _ = update(lua);
            Ok(())
        })?,
    )?;
    for event in ["CursorMoved", "CursorMovedI", "WinScrolled", "BufEnter"] {
        api.create_autocmd(event, &update_opts)?;
    }

    let leave_opts = lua.create_table_with_capacity(0, 2)?;
    leave_opts.set("group", group)?;
    leave_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let _ = close_popup(lua);
            Ok(())
        })?,
    )?;
    api.create_autocmd("WinLeave", &leave_opts)?;

    let hl_opts = lua.create_table_with_capacity(0, 2)?;
    hl_opts.set("group", group)?;
    hl_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            define_hl(lua)?;
            let _ = update(lua);
            Ok(())
        })?,
    )?;
    api.create_autocmd("ColorScheme", &hl_opts)?;

    let settings_opts = lua.create_table_with_capacity(0, 3)?;
    settings_opts.set("group", group)?;
    settings_opts.set("pattern", "NvimCoreSettingsChanged_treesitter")?;
    settings_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let _ = update(lua);
            Ok(())
        })?,
    )?;
    api.create_autocmd("User", &settings_opts)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_common_scope_node_types() {
        assert!(is_scope_type("function_item"));
        assert!(is_scope_type("impl_item"));
        assert!(is_scope_type("match_expression"));
        assert!(!is_scope_type("identifier"));
    }
}
