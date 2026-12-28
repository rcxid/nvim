//! Automatic input source switching hooks and user commands for `im`.

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::components::Toast;

use crate::{ImPlugin, macos};

#[derive(Default)]
struct ImState {
    setup_done: bool,
    enabled_override: Option<bool>,
    cached_default_im: Option<String>,
    saved_insert_im: Option<String>,
}

fn is_enabled(lua: &Lua) -> bool {
    if let Ok(st) = nvim::state_ref::<ImState>(lua) {
        if let Some(flag) = st.enabled_override {
            return flag;
        }
    }
    ImPlugin::settings(lua).get(crate::keys::ENABLED)
}

fn resolved_default_im(lua: &Lua) -> Option<String> {
    let configured = ImPlugin::settings(lua).get(crate::keys::DEFAULT_IM);
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        return Some(trimmed.to_string());
    }
    if let Ok(st) = nvim::state_ref::<ImState>(lua) {
        if let Some(cached) = &st.cached_default_im {
            return Some(cached.clone());
        }
    }
    let detected = macos::detect_ascii_source_id()?;
    if let Ok(mut st) = nvim::state_mut::<ImState>(lua) {
        st.cached_default_im = Some(detected.clone());
    }
    Some(detected)
}

fn switch_to_default(lua: &Lua, record_previous: bool) {
    let Some(default_id) = resolved_default_im(lua) else {
        return;
    };
    let current = macos::current_source_id();
    if record_previous && ImPlugin::settings(lua).get(crate::keys::RESTORE_ON_INSERT) {
        if let Some(cur) = &current {
            if let Ok(mut st) = nvim::state_mut::<ImState>(lua) {
                st.saved_insert_im = if cur != &default_id {
                    Some(cur.clone())
                } else {
                    None
                };
            }
        }
    }
    if current.as_deref() != Some(default_id.as_str()) {
        let _ = macos::select_source_by_id(&default_id);
    }
}

fn restore_insert_im(lua: &Lua) {
    if !ImPlugin::settings(lua).get(crate::keys::RESTORE_ON_INSERT) {
        return;
    }
    let saved = nvim::state_ref::<ImState>(lua)
        .ok()
        .and_then(|st| st.saved_insert_im.clone());
    if let Some(id) = saved {
        let _ = macos::select_source_by_id(&id);
    }
}

pub fn cmd_toggle(lua: &Lua) -> LuaResult<()> {
    let next = !is_enabled(lua);
    nvim::state_mut::<ImState>(lua)?.enabled_override = Some(next);
    let label = if next { "enabled" } else { "disabled" };
    Toast::info(lua, &format!("Auto input source switch {label}"))
}

pub fn cmd_switch_default(lua: &Lua) -> LuaResult<()> {
    let Some(id) = resolved_default_im(lua) else {
        return Toast::warn(lua, "No ASCII input source detected");
    };
    if macos::select_source_by_id(&id) {
        Toast::info(lua, &format!("Input source -> {id}"))
    } else {
        Toast::warn(lua, &format!("Failed to switch input source to {id}"))
    }
}

pub fn cmd_current(lua: &Lua) -> LuaResult<()> {
    let cur = macos::current_source_id().unwrap_or_else(|| "unknown".into());
    let def = resolved_default_im(lua).unwrap_or_else(|| "none".into());
    let state = if is_enabled(lua) { "on" } else { "off" };
    Toast::info(lua, &format!("IM: {cur} (default: {def}, auto: {state})"))
}

pub fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<ImState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreIm", true)?;

    let leave_opts = lua.create_table_with_capacity(0, 2)?;
    leave_opts.set("group", group)?;
    leave_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            if is_enabled(lua) {
                switch_to_default(lua, true);
            }
            Ok(())
        })?,
    )?;
    for event in ["InsertLeave", "CmdlineLeave"] {
        api.create_autocmd(event, &leave_opts)?;
    }

    let focus_opts = lua.create_table_with_capacity(0, 2)?;
    focus_opts.set("group", group)?;
    focus_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            if is_enabled(lua) {
                let mode = nvim::api(lua)?.mode().unwrap_or_default();
                if mode.starts_with('n') {
                    switch_to_default(lua, false);
                }
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("FocusGained", &focus_opts)?;

    let enter_opts = lua.create_table_with_capacity(0, 2)?;
    enter_opts.set("group", group)?;
    enter_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            if is_enabled(lua) {
                restore_insert_im(lua);
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("InsertEnter", &enter_opts)?;
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    tbl.set("toggle", lua.create_function(|lua, ()| cmd_toggle(lua))?)?;
    tbl.set(
        "current",
        lua.create_function(|_, ()| Ok(macos::current_source_id()))?,
    )?;
    tbl.set(
        "detect_default",
        lua.create_function(|lua, ()| Ok(resolved_default_im(lua)))?,
    )?;
    tbl.set(
        "switch_default",
        lua.create_function(|lua, ()| cmd_switch_default(lua))?,
    )?;
    Ok(tbl)
}
