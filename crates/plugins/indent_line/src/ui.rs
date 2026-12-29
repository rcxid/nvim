//! Neovim integration and extmark rendering for `indent_line`.

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::components::Toast;

use crate::{IndentLinePlugin, core::compute_guides};

const NS_NAME: &str = "nvim_core_indent_line";
const HL_GROUP: &str = "NvimCoreIndentLine";

#[derive(Default)]
struct IndentLineState {
    setup_done: bool,
    ns: Option<i64>,
}

fn ensure_ns(lua: &Lua) -> LuaResult<i64> {
    if let Some(ns) = nvim::state_ref::<IndentLineState>(lua)?.ns {
        return Ok(ns);
    }
    let ns = nvim::api(lua)?.create_namespace(NS_NAME)?;
    nvim::state_mut::<IndentLineState>(lua)?.ns = Some(ns);
    Ok(ns)
}

fn define_highlight(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let spec = lua.create_table_with_capacity(0, 3)?;
    spec.set("fg", "#3e4451")?;
    spec.set("nocombine", true)?;
    spec.set("default", true)?;
    let _ = api.set_hl(0, HL_GROUP, &spec);
    Ok(())
}

fn read_buf_indent_step(lua: &Lua, buf: i64) -> usize {
    let Ok(api) = nvim::api(lua) else {
        return 4;
    };
    let sw = api.get_buf_option_int(lua, buf, "shiftwidth").unwrap_or(0);
    let ts = api.get_buf_option_int(lua, buf, "tabstop").unwrap_or(4);
    let step = if sw > 0 { sw } else { ts };
    usize::try_from(step).unwrap_or(4).max(1)
}

pub fn refresh_buf(lua: &Lua, buf: i64) -> LuaResult<()> {
    let ns = ensure_ns(lua)?;
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf).unwrap_or(false) {
        return Ok(());
    }
    if !IndentLinePlugin::settings(lua).get(crate::keys::ENABLED) {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        return Ok(());
    }
    let buftype = api.get_buf_option_str(lua, buf, "buftype")?;
    if !buftype.is_empty() {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        return Ok(());
    }
    let lines = api.buf_get_lines(buf, 0, -1, false)?;
    let ts_raw = api.get_buf_option_int(lua, buf, "tabstop").unwrap_or(4);
    let tabstop = usize::try_from(ts_raw).unwrap_or(4).max(1);
    let shiftwidth = read_buf_indent_step(lua, buf);
    let guide_char = IndentLinePlugin::settings(lua).get(crate::keys::CHAR);
    let ch = if guide_char.is_empty() {
        "▏".to_string()
    } else {
        guide_char
    };

    let guides = compute_guides(&lines, shiftwidth, tabstop);
    let _ = api.buf_clear_namespace(buf, ns, 0, -1);
    for g in guides {
        // safe: buffer row and column indices fit well within `i64`.
        let row = g.row as i64;
        // safe: column index is bounded by leading whitespace length.
        let col = if g.use_win_col {
            g.win_col as i64
        } else {
            g.byte_col as i64
        };
        let _ = api.buf_set_overlay_extmark(lua, buf, ns, row, col, g.use_win_col, &ch, HL_GROUP);
    }
    Ok(())
}

pub fn refresh_current(lua: &Lua) -> LuaResult<()> {
    let buf = nvim::api(lua)?.get_current_buf()?;
    refresh_buf(lua, buf)
}

pub fn cmd_toggle(lua: &Lua) -> LuaResult<()> {
    let next = !IndentLinePlugin::settings(lua).get(crate::keys::ENABLED);
    IndentLinePlugin::settings(lua).set(crate::keys::ENABLED, next, true)?;
    let bufs = nvim::api(lua)?.list_bufs()?;
    for buf in bufs {
        let _ = refresh_buf(lua, buf);
    }
    let label = if next { "enabled" } else { "disabled" };
    Toast::info(lua, &format!("Indent guides {label}"))
}

pub fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<IndentLineState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    define_highlight(lua)?;
    let _ = ensure_ns(lua)?;

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreIndentLine", true)?;
    let opts = lua.create_table_with_capacity(0, 2)?;
    opts.set("group", group)?;
    opts.set(
        "callback",
        lua.create_function(|lua, ev: LuaTable| {
            let buf: i64 = ev.get("buf")?;
            let _ = refresh_buf(lua, buf);
            Ok(())
        })?,
    )?;
    for event in ["BufEnter", "BufWritePost", "TextChanged", "TextChangedI"] {
        api.create_autocmd(event, &opts)?;
    }
    drop(api);

    let _ = refresh_current(lua);
    Ok(())
}
