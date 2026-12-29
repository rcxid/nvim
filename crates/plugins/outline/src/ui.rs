//! Right-side LSP code symbol outline sidebar implemented in Rust.

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{
    nvim,
    panel::{self, PanelEntry, PanelSlot},
    plugin::Plugin,
};
use nvim_ui::{
    components::{
        Toast,
        popup::{hide_cursor, restore_cursor},
    },
    renderer::{PaneView, apply_pane_view},
};

use crate::{
    OutlinePlugin,
    core::{FlatSymbol, find_active_index, symbol_kind_meta},
};

struct OutlineState {
    win: Option<i64>,
    buf: Option<i64>,
    ns: Option<i64>,
    source_win: Option<i64>,
    source_buf: Option<i64>,
    symbols: Vec<FlatSymbol>,
    active_idx: Option<usize>,
    saved_guicursor: Option<Option<String>>,
    setup_done: bool,
}

impl Default for OutlineState {
    fn default() -> Self {
        Self {
            win: None,
            buf: None,
            ns: None,
            source_win: None,
            source_buf: None,
            symbols: Vec::new(),
            active_idx: None,
            saved_guicursor: None,
            setup_done: false,
        }
    }
}

fn effective_width(lua: &Lua) -> i64 {
    let n = OutlinePlugin::settings(lua).get(crate::keys::WIDTH);
    if n >= 18 { n.min(80) } else { 32 }
}

fn is_open_inner(lua: &Lua) -> LuaResult<bool> {
    let (win, buf) = {
        let st = nvim::state_ref::<OutlineState>(lua)?;
        (st.win, st.buf)
    };
    let (Some(w), Some(b)) = (win, buf) else {
        return Ok(false);
    };
    let api = nvim::api(lua)?;
    Ok(api.win_is_valid(w)? && api.buf_is_valid(b)?)
}

fn sync_cursor(lua: &Lua) -> LuaResult<()> {
    let outline_buf = nvim::state_ref::<OutlineState>(lua)?.buf;
    let cur_buf = nvim::api(lua)?.get_current_buf().ok();
    let in_outline = outline_buf.is_some() && cur_buf == outline_buf;

    if in_outline {
        let already_hidden = nvim::state_ref::<OutlineState>(lua)?
            .saved_guicursor
            .is_some();
        if !already_hidden {
            let prev = hide_cursor(lua)?;
            nvim::state_mut::<OutlineState>(lua)?.saved_guicursor = Some(prev);
        }
    } else {
        let saved = nvim::state_mut::<OutlineState>(lua)?.saved_guicursor.take();
        if let Some(prev) = saved {
            restore_cursor(lua, &prev);
        }
    }
    Ok(())
}

/// Iteratively parse LSP `DocumentSymbol[]` or `SymbolInformation[]` tables (no recursion).
fn parse_lsp_symbols(result: LuaValue) -> Vec<FlatSymbol> {
    let LuaValue::Table(root_list) = result else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut stack: Vec<(LuaTable, usize)> = Vec::new();
    let mut top_items = Vec::new();
    for item in root_list.sequence_values::<LuaTable>().flatten() {
        top_items.push(item);
    }
    for item in top_items.into_iter().rev() {
        stack.push((item, 0));
    }

    while let Some((tbl, depth)) = stack.pop() {
        let name = tbl
            .get::<Option<String>>("name")
            .ok()
            .flatten()
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let kind = tbl.get::<Option<i64>>("kind").ok().flatten().unwrap_or(0);
        let detail = tbl
            .get::<Option<String>>("detail")
            .ok()
            .flatten()
            .unwrap_or_default();

        // `DocumentSymbol` uses `selectionRange`/`range`; `SymbolInformation` uses `location.range`.
        let range = tbl
            .get::<Option<LuaTable>>("selectionRange")
            .ok()
            .flatten()
            .or_else(|| tbl.get::<Option<LuaTable>>("range").ok().flatten())
            .or_else(|| {
                tbl.get::<Option<LuaTable>>("location")
                    .ok()
                    .flatten()
                    .and_then(|loc| loc.get::<Option<LuaTable>>("range").ok().flatten())
            });
        let start = range.and_then(|r| r.get::<Option<LuaTable>>("start").ok().flatten());
        let line0 = start
            .as_ref()
            .and_then(|s| s.get::<Option<i64>>("line").ok().flatten())
            .unwrap_or(0)
            .max(0);
        let col0 = start
            .as_ref()
            .and_then(|s| s.get::<Option<i64>>("character").ok().flatten())
            .unwrap_or(0)
            .max(0);
        let line = usize::try_from(line0).unwrap_or(0) + 1;
        let col = usize::try_from(col0).unwrap_or(0);

        out.push(FlatSymbol {
            name,
            detail,
            kind,
            line,
            col,
            depth,
        });

        if let Ok(Some(children)) = tbl.get::<Option<LuaTable>>("children") {
            let mut child_vec = Vec::new();
            for child in children.sequence_values::<LuaTable>().flatten() {
                child_vec.push(child);
            }
            for child in child_vec.into_iter().rev() {
                stack.push((child, depth + 1));
            }
        }
    }

    out
}

fn render(lua: &Lua) -> LuaResult<()> {
    let (win_opt, buf, ns_opt, symbols, active_idx) = {
        let st = nvim::state_ref::<OutlineState>(lua)?;
        (st.win, st.buf, st.ns, st.symbols.clone(), st.active_idx)
    };
    let Some(buf) = buf else {
        return Ok(());
    };
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf)? {
        return Ok(());
    }
    let ns = match ns_opt {
        Some(n) => n,
        None => {
            let n = api.create_namespace("nvim_core_outline")?;
            nvim::state_mut::<OutlineState>(lua)?.ns = Some(n);
            n
        }
    };

    let mut lines = Vec::with_capacity(symbols.len().max(1));
    if symbols.is_empty() {
        lines.push(StyledLine::styled("  No symbols found", "Comment"));
    } else {
        for (idx, sym) in symbols.iter().enumerate() {
            let meta = symbol_kind_meta(sym.kind);
            let indent = "  ".repeat(sym.depth);
            let is_active = active_idx == Some(idx);
            let marker = if is_active { "▸ " } else { "  " };
            let name_hl = if is_active { "Title" } else { "Normal" };
            lines.push(
                StyledLine::empty()
                    .push_styled(marker, if is_active { "Title" } else { "Normal" })
                    .push_plain(indent)
                    .push_styled(meta.icon, meta.hl_group)
                    .push_plain(" ")
                    .push_styled(&sym.name, name_hl),
            );
        }
    }

    drop(api);
    let view = PaneView::from_lines(lines);
    let _ = nvim::api(lua)?.set_buf_option(lua, buf, "modifiable", true);
    apply_pane_view(lua, buf, win_opt, ns, &view)?;
    let _ = nvim::api(lua)?.set_buf_option(lua, buf, "modifiable", false);
    Ok(())
}

pub fn refresh_inner(lua: &Lua) -> LuaResult<()> {
    if !is_open_inner(lua)? {
        return Ok(());
    }
    let source_buf = {
        let st = nvim::state_ref::<OutlineState>(lua)?;
        st.source_buf
    };
    let Some(buf) = source_buf else {
        return render(lua);
    };

    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf)? {
        return Ok(());
    }
    let clients = api.lsp_get_clients(lua, buf, "")?;
    let Some(client) = clients.into_iter().next() else {
        nvim::state_mut::<OutlineState>(lua)?.symbols.clear();
        nvim::state_mut::<OutlineState>(lua)?.active_idx = None;
        drop(api);
        return render(lua);
    };

    let path = api.buf_get_name(buf)?;
    if path.is_empty() {
        return Ok(());
    }
    let uri = api.lsp_uri_from_fname(&path)?;
    let td = lua.create_table_with_capacity(0, 1)?;
    td.set("uri", uri)?;
    let params = lua.create_table_with_capacity(0, 1)?;
    params.set("textDocument", td)?;

    let request_fn: LuaFunction = client.get("request")?;
    let cb = lua.create_function(move |lua, (err, result): (LuaValue, LuaValue)| {
        if !matches!(err, LuaValue::Nil) {
            return Ok(());
        }
        let symbols = parse_lsp_symbols(result);
        let cur_win = nvim::state_ref::<OutlineState>(lua)?.source_win;
        let cur_line = cur_win
            .and_then(|w| nvim::api(lua).ok()?.win_get_cursor(w).ok())
            .and_then(|pos| usize::try_from(pos.row).ok())
            .unwrap_or(1);
        let active_idx = find_active_index(&symbols, cur_line);
        {
            let mut st = nvim::state_mut::<OutlineState>(lua)?;
            st.symbols = symbols;
            st.active_idx = active_idx;
        }
        let _ = render(lua);
        Ok(())
    })?;
    let _ =
        request_fn.call::<LuaValue>((client, "textDocument/documentSymbol", params, cb, buf))?;
    Ok(())
}

fn jump_current(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let outline_win = api.get_current_win()?;
    let row = usize::try_from(api.win_get_cursor(outline_win)?.row)
        .unwrap_or(1)
        .max(1);
    let (target_win, sym) = {
        let st = nvim::state_ref::<OutlineState>(lua)?;
        (st.source_win, st.symbols.get(row - 1).cloned())
    };
    let (Some(win), Some(sym)) = (target_win, sym) else {
        return Ok(());
    };
    if !api.win_is_valid(win)? {
        return Toast::warn(lua, "Source window is no longer valid");
    }
    api.set_current_win(win)?;
    let line_i64 = i64::try_from(sym.line).unwrap_or(1).max(1);
    let col_i64 = i64::try_from(sym.col).unwrap_or(0).max(0);
    api.win_set_cursor(lua, win, line_i64, col_i64)?;
    nvim::state_mut::<OutlineState>(lua)?.active_idx = Some(row - 1);
    drop(api);
    render(lua)
}

pub fn close_inner(lua: &Lua) -> LuaResult<()> {
    let saved = nvim::state_mut::<OutlineState>(lua)?.saved_guicursor.take();
    if let Some(prev) = saved {
        restore_cursor(lua, &prev);
    }
    let win = {
        let mut st = nvim::state_mut::<OutlineState>(lua)?;
        st.win.take()
    };
    if let Some(w) = win {
        let api = nvim::api(lua)?;
        if api.win_is_valid(w)? {
            let _ = api.win_close(w, true);
        }
    }
    panel::unregister(lua, crate::PLUGIN_ID)?;
    Ok(())
}

pub fn open_inner(lua: &Lua) -> LuaResult<()> {
    if is_open_inner(lua)? {
        if let Some(w) = nvim::state_ref::<OutlineState>(lua)?.win {
            let _ = nvim::api(lua)?.set_current_win(w);
        }
        return Ok(());
    }

    let api = nvim::api(lua)?;
    let src_win = api.get_current_win()?;
    let src_buf = api.get_current_buf()?;
    let width = effective_width(lua);

    api.cmd(&format!("botright {width}vnew"))?;
    let win = api.get_current_win()?;
    let buf = api.get_current_buf()?;

    let _ = api.set_buf_option(lua, buf, "buftype", "nofile");
    let _ = api.set_buf_option(lua, buf, "bufhidden", "hide");
    let _ = api.set_buf_option(lua, buf, "swapfile", false);
    let _ = api.set_buf_option(lua, buf, "buflisted", false);
    let _ = api.set_buf_option(lua, buf, "filetype", "nvim_core_outline");
    let _ = api.set_win_option(lua, win, "number", false);
    let _ = api.set_win_option(lua, win, "relativenumber", false);
    let _ = api.set_win_option(lua, win, "winfixwidth", true);
    let _ = api.set_win_option(lua, win, "signcolumn", "no");
    let _ = api.set_win_option(lua, win, "cursorline", true);
    let _ = api.win_set_width(win, width);

    let key_opts = lua.create_table_with_capacity(0, 3)?;
    key_opts.set("buffer", buf)?;
    key_opts.set("silent", true)?;
    key_opts.set("nowait", true)?;
    for lhs in ["<CR>", "l"] {
        api.keymap_set(
            "n",
            lhs,
            lua.create_function(|lua, ()| jump_current(lua))?,
            &key_opts,
        )?;
    }
    api.keymap_set(
        "n",
        "R",
        lua.create_function(|lua, ()| refresh_inner(lua))?,
        &key_opts,
    )?;
    api.keymap_set(
        "n",
        "q",
        lua.create_function(|lua, ()| close_inner(lua))?,
        &key_opts,
    )?;

    panel::register(
        lua,
        PanelEntry {
            id: crate::PLUGIN_ID.into(),
            slot: PanelSlot::Right,
            title: "Outline".into(),
            win,
            buf,
            fixed_size: width,
        },
    )?;

    {
        let mut st = nvim::state_mut::<OutlineState>(lua)?;
        st.win = Some(win);
        st.buf = Some(buf);
        st.source_win = Some(src_win);
        st.source_buf = Some(src_buf);
    }

    // Keep focus on the editor buffer after opening.
    if api.win_is_valid(src_win)? {
        let _ = api.set_current_win(src_win);
    }
    drop(api);

    render(lua)?;
    refresh_inner(lua)
}

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    if is_open_inner(lua)? {
        close_inner(lua)
    } else {
        open_inner(lua)
    }
}

pub fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<OutlineState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreOutline", true)?;

    let enter_opts = lua.create_table_with_capacity(0, 2)?;
    enter_opts.set("group", group)?;
    enter_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let _ = sync_cursor(lua);
            if !is_open_inner(lua)? {
                return Ok(());
            }
            let api = nvim::api(lua)?;
            let win = api.get_current_win()?;
            let buf = api.get_current_buf()?;
            if panel::is_panel_win(lua, win) {
                return Ok(());
            }
            let bt = api
                .get_buf_option_str(lua, buf, "buftype")
                .unwrap_or_default();
            if !bt.is_empty() {
                return Ok(());
            }
            {
                let mut st = nvim::state_mut::<OutlineState>(lua)?;
                st.source_win = Some(win);
                st.source_buf = Some(buf);
            }
            drop(api);
            let _ = refresh_inner(lua);
            Ok(())
        })?,
    )?;
    for event in ["BufEnter", "BufWritePost"] {
        api.create_autocmd(event, &enter_opts)?;
    }

    let move_opts = lua.create_table_with_capacity(0, 2)?;
    move_opts.set("group", group)?;
    move_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            if !is_open_inner(lua)? {
                return Ok(());
            }
            let api = nvim::api(lua)?;
            let win = api.get_current_win()?;
            let src_win = nvim::state_ref::<OutlineState>(lua)?.source_win;
            if Some(win) != src_win {
                return Ok(());
            }
            let cur_line = usize::try_from(api.win_get_cursor(win)?.row)
                .unwrap_or(1)
                .max(1);
            drop(api);
            let changed = {
                let mut st = nvim::state_mut::<OutlineState>(lua)?;
                let next = find_active_index(&st.symbols, cur_line);
                if next != st.active_idx {
                    st.active_idx = next;
                    true
                } else {
                    false
                }
            };
            if changed {
                let _ = render(lua);
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("CursorMoved", &move_opts)?;
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    tbl.set("toggle", lua.create_function(|lua, ()| toggle(lua))?)?;
    tbl.set("open", lua.create_function(|lua, ()| open_inner(lua))?)?;
    tbl.set("close", lua.create_function(|lua, ()| close_inner(lua))?)?;
    tbl.set(
        "refresh",
        lua.create_function(|lua, ()| refresh_inner(lua))?,
    )?;
    Ok(tbl)
}
