//! Signcolumn git gutter rendering and hunk navigation (`M1`).

use std::{
    collections::HashMap,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    components::{Popup, PopupOpts, Toast, viewport_rect},
    layout::WinRect,
    renderer::PaneView,
};

use crate::{
    GitPlugin,
    actions::{
        apply_patch_cached, build_hunk_patch, compute_reset_range, hunk_at_line, resolve_repo_file,
    },
    blame::{blame_line, format_inline_blame, format_relative_age},
    diff::{Hunk, HunkKind, diff_buffer_against_head},
};

const NS_NAME: &str = "nvim_core_git_gutter";
const BLAME_NS_NAME: &str = "nvim_core_git_blame";
const HL_ADD: &str = "NvimCoreGitAdd";
const HL_CHANGE: &str = "NvimCoreGitChange";
const HL_DELETE: &str = "NvimCoreGitDelete";

#[derive(Default)]
struct GitState {
    setup_done: bool,
    ns: Option<i64>,
    blame_ns: Option<i64>,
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
            text: "▌",
            hl: HL_ADD,
        },
        HunkKind::Change => SignSpec {
            text: "▌",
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

fn current_hunk(lua: &Lua) -> LuaResult<Option<Hunk>> {
    let api = nvim::api(lua)?;
    let win = api.get_current_win()?;
    let cur_row = usize::try_from(api.win_get_cursor(win)?.row)
        .unwrap_or(1)
        .max(1);
    drop(api);
    let hunks = ensure_hunks_for_current(lua)?;
    Ok(hunk_at_line(&hunks, cur_row).cloned())
}

pub fn preview_hunk(lua: &Lua) -> LuaResult<()> {
    let Some(hunk) = current_hunk(lua)? else {
        return Toast::info(lua, "No git hunk under cursor");
    };

    let mut lines = Vec::with_capacity(hunk.removed.len() + hunk.added.len() + 1);
    for removed in &hunk.removed {
        lines.push(StyledLine::styled(format!("-{removed}"), "DiagnosticError"));
    }
    for added in &hunk.added {
        lines.push(StyledLine::styled(format!("+{added}"), "DiagnosticOk"));
    }
    if lines.is_empty() {
        lines.push(StyledLine::plain("(empty hunk)"));
    }

    let vp = viewport_rect(lua)?;
    let max_line_len = lines
        .iter()
        .flat_map(StyledLine::spans)
        .map(|s| s.text.chars().count())
        .max()
        .unwrap_or(24);
    let width = i64::try_from(max_line_len + 2)
        .unwrap_or(72)
        .clamp(32, (vp.width - 4).max(32));
    let height = i64::try_from(lines.len())
        .unwrap_or(1)
        .clamp(1, (vp.height - 6).max(3));
    let rect = WinRect {
        row: ((vp.height - height) / 2).max(1),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    };

    let title = format!("Hunk +{}/-{}", hunk.added.len(), hunk.removed.len());
    let mut opts = PopupOpts::default().with_title(title).focus(true);
    opts.namespace = "nvim_core_git_preview";
    let popup = Popup::open(lua, rect, opts)?;
    popup.set_view(lua, &PaneView::from_lines(lines))?;

    for lhs in ["q", "<Esc>"] {
        let p = popup.clone();
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| p.close(lua))?,
        )?;
    }
    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreGitPreview", true)?;
    let leave_opts = lua.create_table_with_capacity(0, 4)?;
    leave_opts.set("group", group)?;
    leave_opts.set("buffer", popup.buf)?;
    leave_opts.set("once", true)?;
    let p_leave = popup;
    leave_opts.set(
        "callback",
        lua.create_function(move |lua, ()| p_leave.close(lua))?,
    )?;
    api.create_autocmd("BufLeave", &leave_opts)?;
    Ok(())
}

fn apply_current_hunk_index(lua: &Lua, reverse: bool) -> LuaResult<()> {
    let Some(hunk) = current_hunk(lua)? else {
        return Toast::info(lua, "No git hunk under cursor");
    };
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let name = api.buf_get_name(buf)?;
    drop(api);

    let Some(repo_file) = resolve_repo_file(Path::new(&name)) else {
        return Toast::warn(lua, "File is not inside a Git repository");
    };
    let patch = build_hunk_patch(&repo_file.rel_path, &hunk);
    match apply_patch_cached(&repo_file.repo_root, &patch, reverse) {
        Ok(()) => {
            let _ = refresh_buf(lua, buf);
            let msg = if reverse {
                "Hunk unstaged"
            } else {
                "Hunk staged"
            };
            Toast::success(lua, msg)
        }
        Err(err) => Toast::error(lua, &format!("Git patch failed: {err}")),
    }
}

pub fn stage_hunk(lua: &Lua) -> LuaResult<()> {
    apply_current_hunk_index(lua, false)
}

pub fn unstage_hunk(lua: &Lua) -> LuaResult<()> {
    apply_current_hunk_index(lua, true)
}

pub fn reset_hunk(lua: &Lua) -> LuaResult<()> {
    let Some(hunk) = current_hunk(lua)? else {
        return Toast::info(lua, "No git hunk under cursor");
    };
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let total = usize::try_from(api.buf_line_count(buf)?.max(0)).unwrap_or(0);
    let range = compute_reset_range(&hunk, total);
    api.buf_set_lines(buf, range.start_row0, range.end_row0, false, range.lines)?;
    drop(api);
    let _ = refresh_buf(lua, buf);
    Toast::success(lua, "Hunk reset (undo with u)")
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn ensure_blame_ns(lua: &Lua) -> LuaResult<i64> {
    if let Some(ns) = nvim::state_ref::<GitState>(lua)?.blame_ns {
        return Ok(ns);
    }
    let ns = nvim::api(lua)?.create_namespace(BLAME_NS_NAME)?;
    nvim::state_mut::<GitState>(lua)?.blame_ns = Some(ns);
    Ok(ns)
}

fn clear_inline_blame(lua: &Lua, buf: i64) -> LuaResult<()> {
    let ns = ensure_blame_ns(lua)?;
    let api = nvim::api(lua)?;
    if api.buf_is_valid(buf).unwrap_or(false) {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
    }
    Ok(())
}

fn update_inline_blame(lua: &Lua) -> LuaResult<()> {
    let buf = nvim::api(lua)?.get_current_buf()?;
    if !GitPlugin::settings(lua).get(crate::keys::INLINE_BLAME) {
        return clear_inline_blame(lua, buf);
    }
    let ns = ensure_blame_ns(lua)?;
    let api = nvim::api(lua)?;
    let buftype = api.get_buf_option_str(lua, buf, "buftype")?;
    if !buftype.is_empty() {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        return Ok(());
    }
    let name = api.buf_get_name(buf)?;
    let win = api.get_current_win()?;
    let row = usize::try_from(api.win_get_cursor(win)?.row)
        .unwrap_or(1)
        .max(1);
    let _ = api.buf_clear_namespace(buf, ns, 0, -1);
    drop(api);

    if name.is_empty() || !Path::new(&name).is_file() {
        return Ok(());
    }
    let Some(info) = blame_line(Path::new(&name), row) else {
        return Ok(());
    };
    let text = format_inline_blame(&info, unix_now_secs());
    let row0 = i64::try_from(row.saturating_sub(1)).unwrap_or(0);
    let _ = nvim::api(lua)?.buf_set_extmark_eol(lua, buf, ns, row0, &text, "Comment");
    Ok(())
}

pub fn blame_popup(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let name = api.buf_get_name(buf)?;
    let win = api.get_current_win()?;
    let row = usize::try_from(api.win_get_cursor(win)?.row)
        .unwrap_or(1)
        .max(1);
    drop(api);

    if name.is_empty() || !Path::new(&name).is_file() {
        return Toast::info(lua, "No file on disk to blame");
    }
    let Some(info) = blame_line(Path::new(&name), row) else {
        return Toast::info(lua, "No git blame info for this line");
    };

    let lines = if info.is_uncommitted {
        vec![StyledLine::styled("Not Committed Yet", "DiagnosticWarn")]
    } else {
        let age = format_relative_age(info.time, unix_now_secs());
        let mut out = vec![
            StyledLine::plain("Commit: ").push_styled(info.sha, "Special"),
            StyledLine::plain("Author: ").push_styled(info.author, "Title"),
        ];
        if !age.is_empty() {
            out.push(StyledLine::plain("When:   ").push_styled(age, "Comment"));
        }
        if !info.summary.is_empty() {
            out.push(StyledLine::plain(""));
            out.push(StyledLine::plain(info.summary));
        }
        out
    };

    let vp = viewport_rect(lua)?;
    let max_len = lines
        .iter()
        .flat_map(StyledLine::spans)
        .map(|s| s.text.chars().count())
        .max()
        .unwrap_or(28);
    let width = i64::try_from(max_len + 2)
        .unwrap_or(60)
        .clamp(30, (vp.width - 4).max(30));
    let height = i64::try_from(lines.len())
        .unwrap_or(1)
        .clamp(1, (vp.height - 6).max(3));
    let rect = WinRect {
        row: ((vp.height - height) / 2).max(1),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    };

    let mut opts = PopupOpts::default().with_title("Git Blame").focus(true);
    opts.namespace = "nvim_core_git_blame_popup";
    let popup = Popup::open(lua, rect, opts)?;
    popup.set_view(lua, &PaneView::from_lines(lines))?;
    for lhs in ["q", "<Esc>"] {
        let p = popup.clone();
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| p.close(lua))?,
        )?;
    }
    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreGitBlamePopup", true)?;
    let leave_opts = lua.create_table_with_capacity(0, 4)?;
    leave_opts.set("group", group)?;
    leave_opts.set("buffer", popup.buf)?;
    leave_opts.set("once", true)?;
    let p_leave = popup;
    leave_opts.set(
        "callback",
        lua.create_function(move |lua, ()| p_leave.close(lua))?,
    )?;
    api.create_autocmd("BufLeave", &leave_opts)?;
    Ok(())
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

    let hold_opts = lua.create_table_with_capacity(0, 2)?;
    hold_opts.set("group", group)?;
    hold_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let _ = update_inline_blame(lua);
            Ok(())
        })?,
    )?;
    api.create_autocmd("CursorHold", &hold_opts)?;

    let move_opts = lua.create_table_with_capacity(0, 2)?;
    move_opts.set("group", group)?;
    move_opts.set(
        "callback",
        lua.create_function(|lua, ev: LuaTable| {
            let buf: i64 = ev.get("buf")?;
            let _ = clear_inline_blame(lua, buf);
            Ok(())
        })?,
    )?;
    api.create_autocmd("CursorMoved", &move_opts)?;

    let cfg_opts = lua.create_table_with_capacity(0, 3)?;
    cfg_opts.set("group", group)?;
    cfg_opts.set(
        "pattern",
        format!("NvimCoreSettingsChanged_{}", crate::PLUGIN_ID),
    )?;
    cfg_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let bufs = nvim::api(lua)?.list_bufs()?;
            for buf in bufs {
                let _ = refresh_buf(lua, buf);
            }
            let _ = update_inline_blame(lua);
            Ok(())
        })?,
    )?;
    api.create_autocmd("User", &cfg_opts)?;
    drop(api);

    let _ = refresh_current(lua);
    Ok(())
}
