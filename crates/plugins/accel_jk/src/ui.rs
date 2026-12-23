//! Neovim `expr` keymap integration for the `accel_jk` plugin.

use std::time::{Duration, Instant};

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};

use crate::{
    AccelJkPlugin,
    config::keys,
    core::{AccelCurve, AccelDirection, AccelTracker, format_motion_expr},
};

#[derive(Default)]
struct AccelState {
    tracker: AccelTracker,
    setup_done: bool,
}

fn should_accelerate(lua: &Lua) -> bool {
    let settings = AccelJkPlugin::settings(lua);
    if !settings.get(keys::ENABLED) {
        return false;
    }
    let Ok(api) = nvim::api(lua) else {
        return false;
    };
    if api.v_count().unwrap_or(0) > 0 {
        return false;
    }
    let Ok(buf) = api.get_current_buf() else {
        return false;
    };
    let buftype = api
        .get_buf_option_str(lua, buf, "buftype")
        .unwrap_or_default();
    if !buftype.is_empty() {
        return false;
    }
    let filetype = api
        .get_buf_option_str(lua, buf, "filetype")
        .unwrap_or_default();
    filetype != "nvim_core_tree"
}

fn step_expr(lua: &Lua, dir: AccelDirection) -> LuaResult<String> {
    if !should_accelerate(lua) {
        if let Ok(mut st) = nvim::state_mut::<AccelState>(lua) {
            st.tracker.reset();
        }
        return Ok(dir.raw_key().to_string());
    }

    let settings = AccelJkPlugin::settings(lua);
    let curve = AccelCurve::from_name(&settings.get(keys::CURVE));
    let reset_ms_i64 = settings.get(keys::RESET_MS).clamp(50, 500);
    let reset_ms = u64::try_from(reset_ms_i64).unwrap_or(150);
    let max_step = settings.get(keys::MAX_STEP).clamp(1, 15);

    let step = nvim::state_mut::<AccelState>(lua)?.tracker.next_step(
        dir,
        Instant::now(),
        Duration::from_millis(reset_ms),
        curve,
        max_step,
    );
    Ok(format_motion_expr(dir, step))
}

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    let settings = AccelJkPlugin::settings(lua);
    let next = !settings.get(keys::ENABLED);
    settings.set(keys::ENABLED, next, true)?;
    if !next {
        nvim::state_mut::<AccelState>(lua)?.tracker.reset();
    }
    let msg = if next {
        "accel_jk: enabled"
    } else {
        "accel_jk: disabled"
    };
    nvim::api(lua)?.notify_info(msg)
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<AccelState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let opts = lua.create_table_with_capacity(0, 3)?;
    opts.set("expr", true)?;
    opts.set("silent", true)?;

    for (mode, desc_suffix) in [("n", "normal"), ("x", "visual")] {
        opts.set("desc", format!("Accelerated j ({desc_suffix})"))?;
        api.keymap_set(
            mode,
            "j",
            lua.create_function(|lua, ()| step_expr(lua, AccelDirection::Down))?,
            &opts,
        )?;
        opts.set("desc", format!("Accelerated k ({desc_suffix})"))?;
        api.keymap_set(
            mode,
            "k",
            lua.create_function(|lua, ()| step_expr(lua, AccelDirection::Up))?,
            &opts,
        )?;
    }
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    tbl.set("toggle", lua.create_function(|lua, ()| toggle(lua))?)?;
    Ok(tbl)
}
