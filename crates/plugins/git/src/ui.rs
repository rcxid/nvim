//! Signcolumn git gutter rendering and hunk navigation (`M1`).

use std::{collections::HashMap, path::Path};

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::components::Toast;

use crate::{
    GitPlugin,
    diff::{Hunk, HunkKind, diff_buffer_against_head},
};

const NS_NAME: &str = "nvim_core_git_gutter";
const HL_ADD: &str = "NvimCoreGitAdd";
const HL_CHANGE: &str = "NvimCoreGitChange";
const HL_DELETE: &str = "NvimCoreGitDelete";

#[derive(Default)]
struct GitState {
    setup_done: bool,
    ns: Option<i64>,
    gutter_override: Option<bool>,
    hunks: HashMap<i64, Vec<Hunk>>,
}

fn ensure_ns(lua: &Lua) -> LuaResult<i64> {
    if let Some(ns) = nvim::state_ref::<GitState>(lua)?.ns {
        return Ok(ns);
    }
    let ns = nvim::api(lua)?.create_namespace(NS_NAME)?;
    nvim::state_mut::<GitState>(lua)?.ns = Some(ns);
    Ok(ns)
}

fn define_highlights(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    for (group, link) in [
        (HL_ADD, "DiagnosticOk"),
        (HL_CHANGE, "DiagnosticWarn"),
        (HL_DELETE, "DiagnosticError"),
    ] {
        let spec = lua.create_table_with_capacity(0, 2)?;
        spec.set("link", link)?;
        spec.set("default", true)?;
        let _ = api.set_hl(0, group, &spec);
    }
    Ok(())
}

fn gutter_enabled(lua: &Lua) -> bool {
    if let Ok(st) = nvim::state_ref::<GitState>(lua) {
        if let Some(flag) = st.gutter_override {
            return flag;
        }
    }
    GitPlugin::settings(lua).get(crate::keys::ENABLE_GUTTER)
}

struct SignSpec {
    text: &'static str,
    hl: &'static str,
}

fn sign_for_kind(kind: HunkKind) -> SignSpec {
    match kind {
        HunkKind::Add => SignSpec {
            text: "▎",
            hl: HL_ADD,
        },
        HunkKind::Change => SignSpec {
            text: "▎",
            hl: HL_CHANGE,
        },
        HunkKind::TopDelete => SignSpec {
            text: "▁",
            hl: HL_DELETE,
        },
        HunkKind::Delete | HunkKind::ChangeDelete => SignSpec {
            text: "▸",
            hl: HL_DELETE,
        },
    }
}

fn render_marks(lua: &Lua, buf: i64, ns: i64, line_count: usize, hunks: &[Hunk]) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    api.buf_clear_namespace(buf, ns, 0, -1)?;
    if line_count == 0 {
        return Ok(());
    }
    let max_row = line_count - 1;
    for hunk in hunks {
        for mark in hunk.sign_marks() {
            let row = mark.line.saturating_sub(1).min(max_row);
            let sign = sign_for_kind(mark.kind);
            // safe: `row` is bounded by `line_count - 1`.
            let _ = api.buf_set_sign_extmark(lua, buf, ns, row as i64, sign.text, sign.hl, 6);
        }
    }
    Ok(())
}

pub fn refresh_buf(lua: &Lua, buf: i64) -> LuaResult<()> {
    let ns = ensure_ns(lua)?;
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf).unwrap_or(false) {
        nvim::state_mut::<GitState>(lua)?.hunks.remove(&buf);
        return Ok(());
    }
    if !gutter_enabled(lua) {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        return Ok(());
    }
    let buftype = api.get_buf_option_str(lua, buf, "buftype")?;
    if !buftype.is_empty() {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        return Ok(());
    }
    let name = api.buf_get_name(buf)?;
    if name.is_empty() || !Path::new(&name).is_file() {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        nvim::state_mut::<GitState>(lua)?.hunks.remove(&buf);
        return Ok(());
    }

    let lines = api.buf_get_lines(buf, 0, -1, false)?;
    let line_count = lines.len();
    drop(api);

    let Some(hunks) = diff_buffer_against_head(Path::new(&name), &lines) else {
        let api = nvim::api(lua)?;
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        drop(api);
        nvim::state_mut::<GitState>(lua)?.hunks.remove(&buf);
        return Ok(());
    };

    render_marks(lua, buf, ns, line_count, &hunks)?;
    nvim::state_mut::<GitState>(lua)?.hunks.insert(buf, hunks);
    Ok(())
}

pub fn refresh_current(lua: &Lua) -> LuaResult<()> {
    let buf = nvim::api(lua)?.get_current_buf()?;
    refresh_buf(lua, buf)
}

fn ensure_hunks_for_current(lua: &Lua) -> LuaResult<Vec<Hunk>> {
    let buf = nvim::api(lua)?.get_current_buf()?;
    if let Some(cached) = nvim::state_ref::<GitState>(lua)?.hunks.get(&buf) {
        return Ok(cached.clone());
    }
    refresh_buf(lua, buf)?;
    Ok(nvim::state_ref::<GitState>(lua)?
        .hunks
        .get(&buf)
        .cloned()
        .unwrap_or_default())
}

fn jump_hunk(lua: &Lua, forward: bool) -> LuaResult<()> {
    let hunks = ensure_hunks_for_current(lua)?;
    if hunks.is_empty() {
        return Toast::info(lua, "No git hunks in buffer");
    }
    let api = nvim::api(lua)?;
    let win = api.get_current_win()?;
    let cur_row = usize::try_from(api.win_get_cursor(win)?.row)
        .unwrap_or(1)
        .max(1);

    let target = if forward {
        hunks
            .iter()
            .map(Hunk::anchor_line)
            .find(|&line| line > cur_row)
            .unwrap_or_else(|| hunks[0].anchor_line())
    } else {
        hunks
            .iter()
            .rev()
            .map(Hunk::anchor_line)
            .find(|&line| line < cur_row)
            .unwrap_or_else(|| hunks[hunks.len() - 1].anchor_line())
    };

    let line_count = api.buf_line_count(api.get_current_buf()?)?.max(1);
    // safe: `target` is 1-based and clamped to `1..=line_count`.
    let clamped = (target as i64).clamp(1, line_count);
    api.win_set_cursor(lua, win, clamped, 0)
}

pub fn next_hunk(lua: &Lua) -> LuaResult<()> {
    jump_hunk(lua, true)
}

pub fn prev_hunk(lua: &Lua) -> LuaResult<()> {
    jump_hunk(lua, false)
}

pub fn toggle_gutter(lua: &Lua) -> LuaResult<()> {
    let next = !gutter_enabled(lua);
    nvim::state_mut::<GitState>(lua)?.gutter_override = Some(next);
    let bufs = nvim::api(lua)?.list_bufs()?;
    for buf in bufs {
        let _ = refresh_buf(lua, buf);
    }
    let state = if next { "enabled" } else { "disabled" };
    Toast::info(lua, &format!("Git gutter {state}"))
}

pub fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<GitState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    define_highlights(lua)?;
    let _ = ensure_ns(lua)?;

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreGit", true)?;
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
    for event in [
        "BufEnter",
        "BufWritePost",
        "TextChanged",
        "TextChangedI",
        "FocusGained",
    ] {
        api.create_autocmd(event, &opts)?;
    }
    drop(api);

    let _ = refresh_current(lua);
    Ok(())
}
