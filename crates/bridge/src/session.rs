//! Per-directory session manager implemented in Rust via `crate::nvim::NvimApi`.

use std::{fs, path::Path};

use mlua::prelude::*;

use crate::nvim;

#[derive(Default)]
struct SessionState {
    started_with_stdin: bool,
    setup_done: bool,
    touched_session: bool,
}

fn ensure_state(lua: &Lua) {
    if lua.app_data_ref::<SessionState>().is_none() {
        lua.set_app_data(SessionState::default());
    }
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
    let fname = nvim_session::session_file_name(&dir);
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
    if !crate::settings::get_bool(lua, "session", "auto_restore", true) {
        return Ok(false);
    }
    ensure_state(lua);
    let stdin = lua
        .app_data_ref::<SessionState>()
        .expect("SessionState present")
        .started_with_stdin;
    if stdin {
        return Ok(false);
    }
    let api = nvim::api(lua)?;
    Ok(api.argc()? == 0 && api.has_ui()?)
}

fn delete_inner(lua: &Lua, cwd: Option<&str>) -> LuaResult<bool> {
    ensure_state(lua);
    let path = session_path(lua, cwd)?;
    if !Path::new(&path).exists() {
        return Ok(false);
    }
    let deleted = fs::remove_file(&path).is_ok();
    if deleted {
        lua.app_data_mut::<SessionState>()
            .expect("SessionState present")
            .touched_session = false;
    }
    Ok(deleted)
}

fn save_inner(lua: &Lua, force: bool, cwd: Option<&str>) -> LuaResult<bool> {
    ensure_state(lua);
    let min_buffers = crate::settings::get_int(lua, "session", "min_buffers", 1).max(1);

    if !force && count_real_file_buffers(lua)? < min_buffers {
        let touched = lua
            .app_data_ref::<SessionState>()
            .expect("SessionState present")
            .touched_session;
        if touched {
            let _ = delete_inner(lua, cwd)?;
        }
        return Ok(false);
    }

    close_floating_windows(lua)?;

    let path = session_path(lua, cwd)?;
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

    lua.app_data_mut::<SessionState>()
        .expect("SessionState present")
        .touched_session = true;
    Ok(true)
}

fn restore_inner(lua: &Lua, cwd: Option<&str>, silent: bool) -> LuaResult<bool> {
    ensure_state(lua);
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

    lua.app_data_mut::<SessionState>()
        .expect("SessionState present")
        .touched_session = true;
    Ok(true)
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    {
        let mut st = lua
            .app_data_mut::<SessionState>()
            .expect("SessionState present");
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
            ensure_state(lua);
            lua.app_data_mut::<SessionState>()
                .expect("SessionState present")
                .started_with_stdin = true;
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
                ensure_state(lua);
                lua.app_data_mut::<SessionState>()
                    .expect("SessionState present")
                    .touched_session = true;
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
            if crate::settings::get_bool(lua, "session", "auto_save", true) {
                let _ = save_inner(lua, false, None)?;
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("VimLeavePre", &leave_opts)?;

    let save_cmd_opts = lua.create_table_with_capacity(0, 1)?;
    save_cmd_opts.set("desc", "Save current directory session")?;
    api.create_user_command(
        "NvimCoreSessionSave",
        lua.create_function(|lua, ()| {
            if save_inner(lua, true, None)? {
                let path = session_path(lua, None)?;
                nvim::api(lua)?.notify_info(&format!("nvim_core: session saved to {path}"))?;
            }
            Ok(())
        })?,
        &save_cmd_opts,
    )?;

    let restore_cmd_opts = lua.create_table_with_capacity(0, 1)?;
    restore_cmd_opts.set("desc", "Restore current directory session")?;
    api.create_user_command(
        "NvimCoreSessionRestore",
        lua.create_function(|lua, ()| {
            let _ = restore_inner(lua, None, false)?;
            Ok(())
        })?,
        &restore_cmd_opts,
    )?;

    let delete_cmd_opts = lua.create_table_with_capacity(0, 1)?;
    delete_cmd_opts.set("desc", "Delete current directory session")?;
    api.create_user_command(
        "NvimCoreSessionDelete",
        lua.create_function(|lua, ()| {
            let api = nvim::api(lua)?;
            if delete_inner(lua, None)? {
                api.notify_info("nvim_core: session deleted")?;
            } else {
                api.notify_info("nvim_core: no saved session to delete")?;
            }
            Ok(())
        })?,
        &delete_cmd_opts,
    )?;

    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "file_name",
        lua.create_function(|_, cwd: String| Ok(nvim_session::session_file_name(&cwd)))?,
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
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    Ok(tbl)
}
