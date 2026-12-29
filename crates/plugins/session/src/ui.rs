//! Per-directory session manager implemented in Rust via `crate::nvim::NvimApi`.

use std::{
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::components::{PagedList, PagedListOpts, Toast, truncate_ellipsis};

use crate::{
    SessionPlugin,
    core::{
        SessionMeta, display_name_from_cwd, extract_cwd_from_vim, format_relative_age,
        meta_file_name_for_vim,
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

const PICKER_NAME_WIDTH: usize = 16;

pub fn open_picker(lua: &Lua) -> LuaResult<()> {
    let entries = Rc::new(list_session_entries(lua)?);
    if entries.is_empty() {
        return Toast::info(lua, "No saved sessions yet");
    }
    let current_path = session_path(lua, None)?;
    let init_idx = entries
        .iter()
        .position(|e| e.vim_path == current_path)
        .unwrap_or(0);
    let now_secs = unix_now_secs();
    let e_render = Rc::clone(&entries);
    let cur_render = current_path;

    let list = PagedList::open(
        lua,
        PagedListOpts::default()
            .with_title(format!("Sessions ({})", entries.len()))
            .with_hints("j/k move  h/l page  <CR> switch  q esc ")
            .with_initial_index(init_idx)
            .with_namespace("nvim_core_session_picker"),
        entries.len(),
        move |idx, selected, width| {
            let Some(entry) = e_render.get(idx) else {
                return StyledLine::plain("");
            };
            let is_current = entry.vim_path == cur_render;
            let buf_label = if entry.meta.buffer_count > 0 {
                format!("{}b", entry.meta.buffer_count)
            } else {
                String::new()
            };
            let age_label = format_relative_age(entry.meta.updated_at, now_secs);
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
            let cwd_max = width.saturating_sub(fixed_used).max(8);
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
            line
        },
    )?;

    let l = list.clone();
    list.bind_action(
        lua,
        "<CR>",
        lua.create_function(move |lua, ()| {
            let target = l.selected_index().and_then(|i| {
                entries
                    .get(i)
                    .map(|e| (e.vim_path.clone(), e.meta.name.clone()))
            });
            l.close(lua)?;
            if let Some((path, name)) = target {
                switch_to_vim_path(lua, &path, &name)?;
            }
            Ok(())
        })?,
    )?;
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
