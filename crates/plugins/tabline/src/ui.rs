//! Neovim integration for the configurable `tabline` plugin.

use mlua::prelude::*;
use nvim_sdk::{
    nvim,
    panel::{self, PanelSlot},
    plugin::Plugin,
};

use crate::{
    TablinePlugin,
    config::keys,
    core::{
        TabItem, TabRange, TablineConfig, compose_tabline_with_width, escape_statusline,
        find_hovered_buf,
    },
};

#[derive(Default)]
struct TablineState {
    hovered_buf: Option<i64>,
    last_editor_buf: Option<i64>,
    ranges: Vec<TabRange>,
    setup_done: bool,
}

struct PrefixResult {
    text: String,
    width: i64,
}

fn define_separator_hl(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let tl_opts = lua.create_table_with_capacity(0, 2)?;
    tl_opts.set("name", "TabLine")?;
    tl_opts.set("link", false)?;
    let tl_hl = api.get_hl(0, &tl_opts)?;

    let nm_opts = lua.create_table_with_capacity(0, 2)?;
    nm_opts.set("name", "Normal")?;
    nm_opts.set("link", false)?;
    let nm_hl = api.get_hl(0, &nm_opts)?;

    let cm_opts = lua.create_table_with_capacity(0, 2)?;
    cm_opts.set("name", "Comment")?;
    cm_opts.set("link", false)?;
    let cm_hl = api.get_hl(0, &cm_opts)?;

    let spec = lua.create_table_with_capacity(0, 2)?;
    if let Ok(bg) = tl_hl.get::<i64>("bg") {
        spec.set("bg", bg)?;
    }
    if let Ok(fg) = cm_hl.get::<i64>("fg") {
        spec.set("fg", fg)?;
    }
    let _ = api.set_hl(0, "NvimCoreTabLineSep", &spec);

    let tree_sep = lua.create_table_with_capacity(0, 2)?;
    if let Ok(bg) = nm_hl.get::<i64>("bg") {
        tree_sep.set("bg", bg)?;
    }
    tree_sep.set("fg", "#3b4048")?;
    let _ = api.set_hl(0, "NvimCoreTabLineTreeSep", &tree_sep);
    Ok(())
}

fn pad_to_width(lua: &Lua, text: &str, width: i64) -> LuaResult<String> {
    let api = nvim::api(lua)?;
    let display_w = api.strdisplaywidth(text)?;
    if display_w >= width {
        return api.strcharpart(text, 0, width);
    }
    let pad_i64 = width - display_w;
    // safe: `display_w < width`, so `pad_i64 > 0`.
    let pad = usize::try_from(pad_i64).unwrap_or(0);
    Ok(format!("{text}{}", " ".repeat(pad)))
}

fn tree_offset_prefix(lua: &Lua) -> LuaResult<PrefixResult> {
    let w = panel::slot_width(lua, PanelSlot::Left)?;
    if w <= 0 {
        return Ok(PrefixResult {
            text: String::new(),
            width: 0,
        });
    }
    let title = panel::slot_title(lua, PanelSlot::Left)?;
    let padded = escape_statusline(&pad_to_width(lua, &title, w)?);
    Ok(PrefixResult {
        text: format!("%#NvimCoreTreeText#{padded}%#NvimCoreTabLineTreeSep#│"),
        width: w + 1,
    })
}

fn click_inner(lua: &Lua, bufnr: i64) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(bufnr).unwrap_or(false) {
        return Ok(());
    }
    let cur_win = api.get_current_win()?;
    if !panel::is_center_win(lua, cur_win) {
        drop(api);
        let maybe_target = panel::find_center_win(lua)?;
        let api = nvim::api(lua)?;
        if let Some(target) = maybe_target {
            api.set_current_win(target)?;
        } else {
            api.cmd("rightbelow vsplit")?;
        }
        return api.set_current_buf(bufnr);
    }
    api.set_current_buf(bufnr)
}

fn close_inner(lua: &Lua, bufnr: i64) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(bufnr).unwrap_or(false) {
        return Ok(());
    }
    if api
        .get_buf_option_bool(lua, bufnr, "modified")
        .unwrap_or(false)
    {
        return api.notify_warn("nvim_core: buffer has unsaved changes");
    }

    if api.get_current_buf()? == bufnr {
        let fallback = api.list_bufs().unwrap_or_default().into_iter().find(|&b| {
            b != bufnr
                && api
                    .get_buf_option_bool(lua, b, "buflisted")
                    .unwrap_or(false)
                && api
                    .get_buf_option_str(lua, b, "buftype")
                    .unwrap_or_default()
                    .is_empty()
        });
        if let Some(b) = fallback {
            api.set_current_buf(b)?;
        }
    }

    let del_opts = lua.create_table_with_capacity(0, 1)?;
    del_opts.set("force", false)?;
    let _ = api.buf_delete(bufnr, &del_opts);
    let _ = api.cmd("redrawtabline");
    Ok(())
}

fn handle_mouse_move(lua: &Lua) -> LuaResult<&'static str> {
    let api = nvim::api(lua)?;
    let pos = api.getmousepos()?;
    let next_hover = if pos.screenrow == 1 {
        let st = nvim::state_ref::<TablineState>(lua)?;
        find_hovered_buf(&st.ranges, pos.screencol)
    } else {
        None
    };

    let changed = {
        let mut st = nvim::state_mut::<TablineState>(lua)?;
        if st.hovered_buf != next_hover {
            st.hovered_buf = next_hover;
            true
        } else {
            false
        }
    };
    if changed {
        api.schedule(lua.create_function(|lua, ()| {
            let _ = nvim::api(lua)?.cmd("redrawtabline");
            Ok(())
        })?)?;
    }
    Ok("<MouseMove>")
}

fn read_config(lua: &Lua) -> LuaResult<TablineConfig> {
    let settings = TablinePlugin::settings(lua);
    let separator = settings.get(keys::SEPARATOR);
    let separator_width = if separator.is_empty() {
        0
    } else {
        nvim::api(lua)?.strdisplaywidth(&separator).unwrap_or(0)
    };
    Ok(TablineConfig {
        show_close_on_hover: settings.get(keys::SHOW_CLOSE_ON_HOVER),
        pad_width: settings.get(keys::PAD_WIDTH),
        separator,
        separator_width,
        show_modified_dot: settings.get(keys::SHOW_MODIFIED_DOT),
    })
}

fn active_editor_buf(lua: &Lua) -> LuaResult<i64> {
    let api = nvim::api(lua)?;
    let cur_win = api.get_current_win()?;
    let cur_buf = api.get_current_buf()?;
    if panel::is_center_win(lua, cur_win) {
        nvim::state_mut::<TablineState>(lua)?.last_editor_buf = Some(cur_buf);
        return Ok(cur_buf);
    }

    let wins = api.tabpage_list_wins(0).unwrap_or_default();
    let cached = nvim::state_ref::<TablineState>(lua)?.last_editor_buf;
    if let Some(last_buf) = cached {
        if api.buf_is_valid(last_buf).unwrap_or(false) {
            for &w in &wins {
                if panel::is_center_win(lua, w) && api.win_get_buf(w).ok() == Some(last_buf) {
                    return Ok(last_buf);
                }
            }
        }
    }

    if let Some(w) = panel::find_center_win(lua)? {
        if let Ok(b) = api.win_get_buf(w) {
            nvim::state_mut::<TablineState>(lua)?.last_editor_buf = Some(b);
            return Ok(b);
        }
    }

    Ok(cur_buf)
}

fn render_inner(lua: &Lua) -> LuaResult<String> {
    let api = nvim::api(lua)?;
    let current = active_editor_buf(lua)?;
    let hovered = nvim::state_ref::<TablineState>(lua)?.hovered_buf;
    let prefix = tree_offset_prefix(lua)?;
    let cfg = read_config(lua)?;

    let mut items = Vec::new();
    for buf in api.list_bufs()? {
        let listed = api
            .get_buf_option_bool(lua, buf, "buflisted")
            .unwrap_or(false);
        let buftype = api
            .get_buf_option_str(lua, buf, "buftype")
            .unwrap_or_default();
        if !listed || !buftype.is_empty() {
            continue;
        }
        let raw_name = api.buf_get_name(buf).unwrap_or_default();
        let is_current = buf == current;
        let is_modified = api
            .get_buf_option_bool(lua, buf, "modified")
            .unwrap_or(false);
        if raw_name.is_empty() && !is_current && !is_modified {
            continue;
        }
        let name = if raw_name.is_empty() {
            "[No Name]".to_string()
        } else {
            api.fnamemodify(&raw_name, ":t").unwrap_or(raw_name)
        };
        let display_width = api.strdisplaywidth(&name).unwrap_or(0);
        items.push(TabItem {
            buf,
            name,
            display_width,
            is_current,
            is_modified,
            is_hovered: Some(buf) == hovered,
        });
    }

    let columns = api.get_global_int(lua, "columns").unwrap_or(0);
    let composed = compose_tabline_with_width(&prefix.text, prefix.width, &items, &cfg, columns);
    nvim::state_mut::<TablineState>(lua)?.ranges = composed.ranges;
    Ok(composed.text)
}

pub fn setup(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    api.set_global_option(lua, "showtabline", 2)?;
    api.set_global_option(lua, "mousemoveevent", true)?;
    define_separator_hl(lua)?;
    api.set_global_option(
        lua,
        "tabline",
        "%!v:lua.require'nvim_core'.tabline.render()",
    )?;

    {
        let mut st = nvim::state_mut::<TablineState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let augroup = api.create_augroup(lua, "NvimCoreTabline", true)?;
    let hl_opts = lua.create_table_with_capacity(0, 2)?;
    hl_opts.set("group", augroup)?;
    hl_opts.set(
        "callback",
        lua.create_function(|lua, ()| define_separator_hl(lua))?,
    )?;
    api.create_autocmd("ColorScheme", &hl_opts)?;

    let map_opts = lua.create_table_with_capacity(0, 2)?;
    map_opts.set("expr", true)?;
    map_opts.set("silent", true)?;
    let move_cb = lua.create_function(|lua, ()| handle_mouse_move(lua))?;
    for mode in ["n", "i", "v"] {
        api.keymap_set(mode, "<MouseMove>", move_cb.clone(), &map_opts)?;
    }
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup(lua))?)?;
    tbl.set("render", lua.create_function(|lua, ()| render_inner(lua))?)?;
    tbl.set(
        "click",
        lua.create_function(|lua, (buf, _rest): (i64, LuaVariadic<LuaValue>)| {
            click_inner(lua, buf)
        })?,
    )?;
    tbl.set(
        "close",
        lua.create_function(|lua, (buf, _rest): (i64, LuaVariadic<LuaValue>)| {
            close_inner(lua, buf)
        })?,
    )?;
    Ok(tbl)
}
