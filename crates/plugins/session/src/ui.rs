//! Per-directory session manager implemented in Rust via `crate::nvim::NvimApi`.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    components::{
        Popup, PopupOpts, Toast,
        popup::{hide_cursor, restore_cursor},
        viewport_rect,
    },
    layout::WinRect,
    renderer::PaneView,
};

use crate::{
    SessionPlugin,
    core::{
        SESSION_PAGE_SIZE, SessionMeta, clamp_cursor, display_name_from_cwd, extract_cwd_from_vim,
        format_relative_age, meta_file_name_for_vim, paginate, truncate_ellipsis,
    },
};

#[derive(Default)]
struct SessionState {
    started_with_stdin: bool,
    setup_done: bool,
    touched_session: bool,
}

fn sessions_dir(lua: &Lua) -> LuaResult<String> {
    let data = nvim::api(lua)?.stdpath("data")?;
    Ok(Path::new(&data)
        .join("nvim_core")
        .join("sessions")
        .to_string_lossy()
        .to_string())
}

fn session_path(lua: &Lua, cwd: Option<&str>) -> LuaResult<String> {
    let dir = match cwd {
        Some(c) if !c.is_empty() => c.to_string(),
        _ => nvim::api(lua)?.getcwd()?,
    };
    let fname = crate::session_file_name(&dir);
    Ok(Path::new(&sessions_dir(lua)?)
        .join(fname)
        .to_string_lossy()
        .to_string())
}

fn count_real_file_buffers(lua: &Lua) -> LuaResult<i64> {
    let api = nvim::api(lua)?;
    let mut count = 0i64;
    for buf in api.list_bufs()? {
        if api.get_buf_option_bool(lua, buf, "buflisted")?
            && api.get_buf_option_str(lua, buf, "buftype")?.is_empty()
        {
            let name = api.buf_get_name(buf)?;
            if !name.is_empty() && Path::new(&name).is_file() {
                count += 1;
            }
        }
    }
    Ok(count)
}

fn close_floating_windows(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    for win in api.list_wins()? {
        let cfg = api.win_get_config(win)?;
        let rel: Option<String> = cfg.get("relative")?;
        if rel.as_deref().is_some_and(|r| !r.is_empty()) {
            let _ = api.win_close(win, true);
        }
    }
    Ok(())
}

fn should_auto_restore(lua: &Lua) -> LuaResult<bool> {
    if !SessionPlugin::settings(lua).get(crate::keys::AUTO_RESTORE) {
        return Ok(false);
    }
    let stdin = nvim::state_ref::<SessionState>(lua)?.started_with_stdin;
    if stdin {
        return Ok(false);
    }
    let api = nvim::api(lua)?;
    Ok(api.argc()? == 0 && api.has_ui()?)
}

fn meta_path_for(vim_path: &Path) -> PathBuf {
    let fname = vim_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("session.vim");
    vim_path.with_file_name(meta_file_name_for_vim(fname))
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn has_modified_buffers(lua: &Lua) -> LuaResult<bool> {
    let api = nvim::api(lua)?;
    for buf in api.list_bufs()? {
        if api.get_buf_option_bool(lua, buf, "buflisted")?
            && api.get_buf_option_str(lua, buf, "buftype")?.is_empty()
            && api.get_buf_option_bool(lua, buf, "modified")?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

struct SessionEntry {
    vim_path: String,
    meta: SessionMeta,
}

fn load_session_entry(vim_path: &Path) -> Option<SessionEntry> {
    let mpath = meta_path_for(vim_path);
    if let Ok(raw) = fs::read_to_string(&mpath) {
        if let Ok(meta) = serde_json::from_str::<SessionMeta>(&raw) {
            return Some(SessionEntry {
                vim_path: vim_path.to_string_lossy().to_string(),
                meta,
            });
        }
    }
    // Fallback for legacy `.vim` files written before sidecar `.json` metadata existed.
    let vim_text = fs::read_to_string(vim_path).ok()?;
    let cwd = extract_cwd_from_vim(&vim_text).unwrap_or_else(|| {
        vim_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("session")
            .to_string()
    });
    let updated_at = fs::metadata(vim_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some(SessionEntry {
        vim_path: vim_path.to_string_lossy().to_string(),
        meta: SessionMeta {
            name: display_name_from_cwd(&cwd),
            cwd,
            updated_at,
            buffer_count: 0,
        },
    })
}

fn list_session_entries(lua: &Lua) -> LuaResult<Vec<SessionEntry>> {
    let dir = sessions_dir(lua)?;
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(Vec::new());
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("vim") {
            if let Some(item) = load_session_entry(&path) {
                list.push(item);
            }
        }
    }
    list.sort_by(|a, b| {
        b.meta
            .updated_at
            .cmp(&a.meta.updated_at)
            .then_with(|| a.meta.name.cmp(&b.meta.name))
    });
    Ok(list)
}

fn delete_inner(lua: &Lua, cwd: Option<&str>) -> LuaResult<bool> {
    let path = session_path(lua, cwd)?;
    let vim_path = Path::new(&path);
    let mpath = meta_path_for(vim_path);
    let _ = fs::remove_file(&mpath);
    if !vim_path.exists() {
        return Ok(false);
    }
    let deleted = fs::remove_file(vim_path).is_ok();
    if deleted {
        nvim::state_mut::<SessionState>(lua)?.touched_session = false;
    }
    Ok(deleted)
}

fn save_inner(lua: &Lua, force: bool, cwd: Option<&str>) -> LuaResult<bool> {
    let min_buffers = SessionPlugin::settings(lua)
        .get(crate::keys::MIN_BUFFERS)
        .max(1);
    let buf_count = count_real_file_buffers(lua)?;

    if !force && buf_count < min_buffers {
        let touched = nvim::state_ref::<SessionState>(lua)?.touched_session;
        if touched {
            let _ = delete_inner(lua, cwd)?;
        }
        return Ok(false);
    }

    close_floating_windows(lua)?;

    let resolved_cwd = match cwd {
        Some(c) if !c.is_empty() => c.to_string(),
        _ => nvim::api(lua)?.getcwd()?,
    };
    let path = session_path(lua, Some(&resolved_cwd))?;
    if let Some(parent) = Path::new(&path).parent() {
        fs::create_dir_all(parent)
            .map_err(|e| LuaError::runtime(format!("failed to create sessions dir: {e}")))?;
    }

    let api = nvim::api(lua)?;
    let prev_opt = api.get_global_str(lua, "sessionoptions")?;
    api.set_global_option(
        lua,
        "sessionoptions",
        "buffers,curdir,folds,tabpages,winsize,winpos",
    )?;
    let escaped = api.fnameescape(&path)?;
    let res = api.cmd(&format!("silent! mksession! {escaped}"));
    let _ = api.set_global_option(lua, "sessionoptions", prev_opt);

    if let Err(err) = res {
        let _ = api.notify_warn(&format!("nvim_core: failed to save session: {err}"));
        return Ok(false);
    }

    let meta = SessionMeta {
        name: display_name_from_cwd(&resolved_cwd),
        cwd: resolved_cwd,
        updated_at: unix_now_secs(),
        buffer_count: buf_count,
    };
    if let Ok(json) = serde_json::to_string_pretty(&meta) {
        let _ = fs::write(meta_path_for(Path::new(&path)), json);
    }

    nvim::state_mut::<SessionState>(lua)?.touched_session = true;
    Ok(true)
}

fn restore_inner(lua: &Lua, cwd: Option<&str>, silent: bool) -> LuaResult<bool> {
    let path = session_path(lua, cwd)?;
    let api = nvim::api(lua)?;
    if !Path::new(&path).is_file() {
        if !silent {
            let _ = api.notify_info("nvim_core: no saved session for current directory");
        }
        return Ok(false);
    }

    let escaped = api.fnameescape(&path)?;
    if let Err(err) = api.cmd(&format!("silent! source {escaped}")) {
        let _ = api.notify_warn(&format!("nvim_core: failed to restore session: {err}"));
        return Ok(false);
    }

    nvim::state_mut::<SessionState>(lua)?.touched_session = true;
    Ok(true)
}

fn switch_to_vim_path(lua: &Lua, vim_path: &str, name: &str) -> LuaResult<()> {
    if has_modified_buffers(lua)? {
        return Toast::warn(lua, "Unsaved buffers exist; save before switching session");
    }
    if SessionPlugin::settings(lua).get(crate::keys::AUTO_SAVE) {
        let _ = save_inner(lua, false, None)?;
    }

    // Track and close registered panel windows before wiping buffers so stale panel
    // splits from an older session script never corrupt the layout or tabline offset.
    let had_tree = nvim_sdk::panel::entries(lua)
        .unwrap_or_default()
        .iter()
        .any(|e| e.id == "tree");
    let panel_wins: Vec<i64> = nvim_sdk::panel::entries(lua)
        .unwrap_or_default()
        .into_iter()
        .map(|e| e.win)
        .collect();

    let api = nvim::api(lua)?;
    for win in panel_wins {
        if api.win_is_valid(win).unwrap_or(false) {
            let _ = api.win_close(win, true);
        }
    }
    let _ = api.cmd("silent! %bdelete!");
    let escaped = api.fnameescape(vim_path)?;
    if let Err(err) = api.cmd(&format!("silent! source {escaped}")) {
        return Toast::error(lua, &format!("Failed to switch session: {err}"));
    }

    // Reopen tree if it was open and refresh its root to the switched session's cwd.
    if had_tree {
        if let Some(tree_tbl) = api.loaded_core_module("tree")? {
            if let Ok(open_fn) = tree_tbl.get::<LuaFunction>("open") {
                let cwd = api.getcwd().ok();
                drop(api);
                let _ = open_fn.call::<()>(cwd);
            }
        }
    }

    let api = nvim::api(lua)?;
    let _ = api.cmd("redrawtabline");
    let _ = api.cmd("redrawstatus");
    drop(api);
    nvim::state_mut::<SessionState>(lua)?.touched_session = true;
    Toast::success(lua, &format!("Switched session -> {name}"))
}

pub fn cmd_save(lua: &Lua) -> LuaResult<()> {
    if save_inner(lua, true, None)? {
        let path = session_path(lua, None)?;
        Toast::success(lua, &format!("Session saved: {path}"))?;
    }
    Ok(())
}

pub fn cmd_restore(lua: &Lua) -> LuaResult<()> {
    let _ = restore_inner(lua, None, false)?;
    Ok(())
}

pub fn cmd_delete(lua: &Lua) -> LuaResult<()> {
    if delete_inner(lua, None)? {
        Toast::success(lua, "Session deleted")
    } else {
        Toast::info(lua, "No saved session to delete")
    }
}

const PICKER_WIDTH: i64 = 78;
const PICKER_NAME_WIDTH: usize = 16;

struct PickerState {
    entries: Vec<SessionEntry>,
    current_path: String,
    page_size: usize,
    width: usize,
    page: usize,
    cursor: usize,
    now_secs: u64,
    saved_cursor: Option<String>,
    closed: bool,
}

impl PickerState {
    fn render_lines(&self) -> Vec<StyledLine> {
        let range = paginate(self.entries.len(), self.page, self.page_size);
        let mut lines = Vec::with_capacity(self.page_size + 2);
        let page_len = range.end.saturating_sub(range.start);
        let cursor = clamp_cursor(self.cursor, page_len);

        for row in 0..self.page_size {
            let idx = range.start + row;
            if idx >= range.end {
                lines.push(StyledLine::plain(""));
                continue;
            }
            let Some(entry) = self.entries.get(idx) else {
                lines.push(StyledLine::plain(""));
                continue;
            };
            let selected = row == cursor;
            let is_current = entry.vim_path == self.current_path;
            let buf_label = if entry.meta.buffer_count > 0 {
                format!("{}b", entry.meta.buffer_count)
            } else {
                String::new()
            };
            let age_label = format_relative_age(entry.meta.updated_at, self.now_secs);
            let right_meta = match (buf_label.is_empty(), age_label.is_empty()) {
                (true, true) => String::new(),
                (false, true) => buf_label,
                (true, false) => age_label,
                (false, false) => format!("{buf_label}  {age_label}"),
            };

            let prefix_len = 5; // " ▸ ● "
            let name_display = truncate_ellipsis(&entry.meta.name, PICKER_NAME_WIDTH);
            let name_pad = PICKER_NAME_WIDTH.saturating_sub(name_display.chars().count());
            let right_len = if right_meta.is_empty() {
                0
            } else {
                right_meta.chars().count() + 2
            };
            let fixed_used = prefix_len + PICKER_NAME_WIDTH + 2 + right_len + 1;
            let cwd_max = self.width.saturating_sub(fixed_used).max(8);
            let cwd_display = truncate_ellipsis(&entry.meta.cwd, cwd_max);
            let cwd_pad = cwd_max.saturating_sub(cwd_display.chars().count());

            let mut line = StyledLine::empty();
            line = if selected {
                line.push_styled(" ▸ ", "Title")
            } else {
                line.push_plain("   ")
            };
            line = if is_current {
                line.push_styled("● ", "DiagnosticOk")
            } else {
                line.push_plain("  ")
            };
            line = line.push_styled(&name_display, if selected { "Title" } else { "Normal" });
            if name_pad > 0 {
                line = line.push_plain(" ".repeat(name_pad));
            }
            line = line
                .push_plain("  ")
                .push_styled(&cwd_display, if selected { "Normal" } else { "Comment" });
            if !right_meta.is_empty() {
                line = line
                    .push_plain(" ".repeat(cwd_pad + 2))
                    .push_styled(&right_meta, "Comment");
            }
            lines.push(line);
        }

        let divider = "─".repeat(self.width);
        lines.push(StyledLine::styled(divider, "FloatBorder"));

        let page_info = format!(" Page {}/{}", range.page + 1, range.total_pages);
        let hints = "j/k move  h/l page  <CR> switch  q esc ";
        let footer_gap = self
            .width
            .saturating_sub(page_info.chars().count() + hints.chars().count())
            .max(1);
        let footer = StyledLine::empty()
            .push_styled(page_info, "Special")
            .push_plain(" ".repeat(footer_gap))
            .push_styled(hints, "Comment");
        lines.push(footer);
        lines
    }

    fn selected_entry(&self) -> Option<&SessionEntry> {
        let range = paginate(self.entries.len(), self.page, self.page_size);
        let page_len = range.end.saturating_sub(range.start);
        if page_len == 0 {
            return None;
        }
        let cursor = clamp_cursor(self.cursor, page_len);
        self.entries.get(range.start + cursor)
    }

    fn move_row(&mut self, delta: isize) {
        let total = self.entries.len();
        if total == 0 {
            return;
        }
        let range = paginate(total, self.page, self.page_size);
        let page_len = range.end.saturating_sub(range.start);
        if page_len == 0 {
            return;
        }
        let size = self.page_size.max(1);
        let cur = clamp_cursor(self.cursor, page_len);
        let global = (range.start + cur).min(total - 1);
        let step = delta.unsigned_abs() % total;
        let next_global = if delta >= 0 {
            (global + step) % total
        } else {
            (global + total - step) % total
        };
        self.page = next_global / size;
        self.cursor = next_global % size;
    }

    fn move_page(&mut self, delta: isize) {
        let range = paginate(self.entries.len(), self.page, self.page_size);
        if range.total_pages <= 1 {
            return;
        }
        let next_page = if delta >= 0 {
            range.page.saturating_add(1).min(range.total_pages - 1)
        } else {
            range.page.saturating_sub(1)
        };
        if next_page != range.page {
            self.page = next_page;
            let next_range = paginate(self.entries.len(), self.page, self.page_size);
            let next_len = next_range.end.saturating_sub(next_range.start);
            self.cursor = clamp_cursor(self.cursor, next_len);
        }
    }
}

fn render_picker(lua: &Lua, popup: &Popup, state: &PickerState) -> LuaResult<()> {
    let range = paginate(state.entries.len(), state.page, state.page_size);
    let page_len = range.end.saturating_sub(range.start);
    let cursor_row = if page_len == 0 {
        1
    } else {
        clamp_cursor(state.cursor, page_len) + 1
    };
    let view = PaneView::from_lines(state.render_lines()).with_cursor_row(cursor_row);
    popup.set_view(lua, &view)
}

fn close_picker(lua: &Lua, popup: &Popup, state: &Rc<RefCell<PickerState>>) -> LuaResult<()> {
    let saved = {
        let mut st = state.borrow_mut();
        if st.closed {
            return Ok(());
        }
        st.closed = true;
        st.saved_cursor.take()
    };
    restore_cursor(lua, &saved);
    popup.close(lua)
}

pub fn open_picker(lua: &Lua) -> LuaResult<()> {
    let entries = list_session_entries(lua)?;
    if entries.is_empty() {
        return Toast::info(lua, "No saved sessions yet");
    }
    let current_path = session_path(lua, None)?;
    let vp = viewport_rect(lua)?;
    let max_width = (vp.width - 4).max(36).min(vp.width);
    let width = PICKER_WIDTH.min(max_width);
    let max_page = (vp.height - 6).clamp(3, 100);
    // safe: `max_page` is clamped to `3..=100`, well inside `usize`.
    let page_size = SESSION_PAGE_SIZE.min(max_page as usize);
    // safe: `page_size` is at most `SESSION_PAGE_SIZE` (10), well inside `i64`.
    let height = page_size as i64 + 2;
    let rect = WinRect {
        row: ((vp.height - height) / 2).max(1),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    };

    let (init_page, init_cursor) = entries
        .iter()
        .position(|e| e.vim_path == current_path)
        .map_or((0, 0), |idx| (idx / page_size, idx % page_size));

    let total = entries.len();
    let saved_cursor = hide_cursor(lua).ok().flatten();
    let mut opts = PopupOpts::default()
        .with_title(format!("Sessions ({total})"))
        .focus(true)
        .cursorline(true);
    opts.namespace = "nvim_core_session_picker";
    let popup = Popup::open(lua, rect, opts)?;

    let state = Rc::new(RefCell::new(PickerState {
        entries,
        current_path,
        page_size,
        // safe: `width` is positive and clamped to viewport columns.
        width: width as usize,
        page: init_page,
        cursor: init_cursor,
        now_secs: unix_now_secs(),
        saved_cursor,
        closed: false,
    }));

    render_picker(lua, &popup, &state.borrow())?;

    let bind_move = |lhs: &str, delta: isize| -> LuaResult<()> {
        let p = popup.clone();
        let st = Rc::clone(&state);
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| {
                st.borrow_mut().move_row(delta);
                render_picker(lua, &p, &st.borrow())
            })?,
        )
    };
    bind_move("j", 1)?;
    bind_move("<Down>", 1)?;
    bind_move("k", -1)?;
    bind_move("<Up>", -1)?;

    let bind_page = |lhs: &str, delta: isize| -> LuaResult<()> {
        let p = popup.clone();
        let st = Rc::clone(&state);
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| {
                st.borrow_mut().move_page(delta);
                render_picker(lua, &p, &st.borrow())
            })?,
        )
    };
    bind_page("l", 1)?;
    bind_page("<Right>", 1)?;
    bind_page("]", 1)?;
    bind_page("<PageDown>", 1)?;
    bind_page("h", -1)?;
    bind_page("<Left>", -1)?;
    bind_page("[", -1)?;
    bind_page("<PageUp>", -1)?;

    {
        let p = popup.clone();
        let st = Rc::clone(&state);
        popup.bind_keymap(
            lua,
            "n",
            "gg",
            lua.create_function(move |lua, ()| {
                st.borrow_mut().cursor = 0;
                render_picker(lua, &p, &st.borrow())
            })?,
        )?;
    }
    {
        let p = popup.clone();
        let st = Rc::clone(&state);
        popup.bind_keymap(
            lua,
            "n",
            "G",
            lua.create_function(move |lua, ()| {
                {
                    let mut guard = st.borrow_mut();
                    let range = paginate(guard.entries.len(), guard.page, guard.page_size);
                    guard.cursor = range.end.saturating_sub(range.start).saturating_sub(1);
                }
                render_picker(lua, &p, &st.borrow())
            })?,
        )?;
    }

    {
        let p = popup.clone();
        let st = Rc::clone(&state);
        popup.bind_keymap(
            lua,
            "n",
            "<CR>",
            lua.create_function(move |lua, ()| {
                let target = st
                    .borrow()
                    .selected_entry()
                    .map(|e| (e.vim_path.clone(), e.meta.name.clone()));
                close_picker(lua, &p, &st)?;
                if let Some((path, name)) = target {
                    switch_to_vim_path(lua, &path, &name)?;
                }
                Ok(())
            })?,
        )?;
    }

    for lhs in ["q", "<Esc>"] {
        let p = popup.clone();
        let st = Rc::clone(&state);
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| close_picker(lua, &p, &st))?,
        )?;
    }

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreSessionPicker", true)?;
    let leave_opts = lua.create_table_with_capacity(0, 4)?;
    leave_opts.set("group", group)?;
    leave_opts.set("buffer", popup.buf)?;
    leave_opts.set("once", true)?;
    let p_leave = popup;
    let st_leave = state;
    leave_opts.set(
        "callback",
        lua.create_function(move |lua, ()| close_picker(lua, &p_leave, &st_leave))?,
    )?;
    api.create_autocmd("BufLeave", &leave_opts)?;
    Ok(())
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<SessionState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreSession", true)?;

    let stdin_opts = lua.create_table_with_capacity(0, 2)?;
    stdin_opts.set("group", group)?;
    stdin_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            nvim::state_mut::<SessionState>(lua)?.started_with_stdin = true;
            Ok(())
        })?,
    )?;
    api.create_autocmd("StdinReadPre", &stdin_opts)?;

    let enter_opts = lua.create_table_with_capacity(0, 3)?;
    enter_opts.set("group", group)?;
    enter_opts.set("nested", true)?;
    enter_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            if should_auto_restore(lua)? {
                let _ = restore_inner(lua, None, true)?;
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("VimEnter", &enter_opts)?;

    let del_opts = lua.create_table_with_capacity(0, 2)?;
    del_opts.set("group", group)?;
    del_opts.set(
        "callback",
        lua.create_function(|lua, ev: LuaTable| {
            let buf: i64 = ev.get("buf")?;
            let api = nvim::api(lua)?;
            let buftype = api.get_buf_option_str(lua, buf, "buftype")?;
            let name = api.buf_get_name(buf)?;
            if buftype.is_empty() && !name.is_empty() {
                nvim::state_mut::<SessionState>(lua)?.touched_session = true;
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("BufDelete", &del_opts)?;

    let leave_opts = lua.create_table_with_capacity(0, 2)?;
    leave_opts.set("group", group)?;
    leave_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            if SessionPlugin::settings(lua).get(crate::keys::AUTO_SAVE) {
                let _ = save_inner(lua, false, None)?;
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("VimLeavePre", &leave_opts)?;
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "file_name",
        lua.create_function(|_, cwd: String| Ok(crate::session_file_name(&cwd)))?,
    )?;
    tbl.set(
        "sessions_dir",
        lua.create_function(|lua, ()| sessions_dir(lua))?,
    )?;
    tbl.set(
        "session_path",
        lua.create_function(|lua, cwd: Option<String>| session_path(lua, cwd.as_deref()))?,
    )?;
    tbl.set(
        "save",
        lua.create_function(|lua, opts: Option<LuaTable>| {
            let (force, cwd) = match opts {
                Some(t) => (
                    t.get::<Option<bool>>("force")?.unwrap_or(false),
                    t.get::<Option<String>>("cwd")?,
                ),
                None => (false, None),
            };
            save_inner(lua, force, cwd.as_deref())
        })?,
    )?;
    tbl.set(
        "restore",
        lua.create_function(|lua, opts: Option<LuaTable>| {
            let (cwd, silent) = match opts {
                Some(t) => (
                    t.get::<Option<String>>("cwd")?,
                    t.get::<Option<bool>>("silent")?.unwrap_or(false),
                ),
                None => (None, false),
            };
            restore_inner(lua, cwd.as_deref(), silent)
        })?,
    )?;
    tbl.set(
        "delete",
        lua.create_function(|lua, opts: Option<LuaTable>| {
            let cwd = match opts {
                Some(t) => t.get::<Option<String>>("cwd")?,
                None => None,
            };
            delete_inner(lua, cwd.as_deref())
        })?,
    )?;
    tbl.set("list", lua.create_function(|lua, ()| open_picker(lua))?)?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    Ok(tbl)
}
