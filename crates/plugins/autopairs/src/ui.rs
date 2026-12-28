//! Neovim insert-mode `expr` keymap integration for the `autopairs` plugin.

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};

use crate::{
    AutopairsPlugin,
    config::keys,
    core::{
        PairNeighbors, char_before_and_after, matching_close, should_auto_close,
        should_delete_pair, should_expand_cr, should_skip_close, should_step_over_quote,
    },
};

#[derive(Default)]
struct AutopairsState {
    setup_done: bool,
}

fn current_neighbors_and_ft(lua: &Lua) -> Option<BufferCtx> {
    let api = nvim::api(lua).ok()?;
    let buf = api.get_current_buf().ok()?;
    let buftype = api
        .get_buf_option_str(lua, buf, "buftype")
        .unwrap_or_default();
    if !buftype.is_empty() {
        return None;
    }
    let filetype = api
        .get_buf_option_str(lua, buf, "filetype")
        .unwrap_or_default();
    let pos = api.win_get_cursor(0).ok()?;
    let line = api
        .buf_get_lines(buf, pos.row - 1, pos.row, false)
        .ok()
        .and_then(|mut v| v.pop())
        .unwrap_or_default();
    let col = usize::try_from(pos.col.max(0)).unwrap_or(0);
    Some(BufferCtx {
        neighbors: char_before_and_after(&line, col),
        filetype,
    })
}

struct BufferCtx {
    neighbors: PairNeighbors,
    filetype: String,
}

fn handle_open(lua: &Lua, open: char) -> LuaResult<String> {
    let settings = AutopairsPlugin::settings(lua);
    if !settings.get(keys::ENABLED) {
        return Ok(open.to_string());
    }
    let Some(ctx) = current_neighbors_and_ft(lua) else {
        return Ok(open.to_string());
    };
    if settings.get(keys::SKIP_NEXT) && should_step_over_quote(open, ctx.neighbors.next) {
        return Ok("<Right>".to_string());
    }
    if should_auto_close(open, ctx.neighbors, &ctx.filetype) {
        if let Some(close) = matching_close(open) {
            return Ok(format!("{open}{close}<Left>"));
        }
    }
    Ok(open.to_string())
}

fn handle_close(lua: &Lua, close: char) -> LuaResult<String> {
    let settings = AutopairsPlugin::settings(lua);
    if !settings.get(keys::ENABLED) || !settings.get(keys::SKIP_NEXT) {
        return Ok(close.to_string());
    }
    let Some(ctx) = current_neighbors_and_ft(lua) else {
        return Ok(close.to_string());
    };
    if should_skip_close(close, ctx.neighbors.next) {
        Ok("<Right>".to_string())
    } else {
        Ok(close.to_string())
    }
}

fn handle_bs(lua: &Lua) -> LuaResult<String> {
    let settings = AutopairsPlugin::settings(lua);
    if !settings.get(keys::ENABLED) || !settings.get(keys::DELETE_PAIR) {
        return Ok("<BS>".to_string());
    }
    let Some(ctx) = current_neighbors_and_ft(lua) else {
        return Ok("<BS>".to_string());
    };
    if should_delete_pair(ctx.neighbors) {
        Ok("<BS><Del>".to_string())
    } else {
        Ok("<BS>".to_string())
    }
}

fn handle_cr(lua: &Lua) -> LuaResult<String> {
    let settings = AutopairsPlugin::settings(lua);
    if !settings.get(keys::ENABLED) || !settings.get(keys::EXPAND_CR) {
        return Ok("<CR>".to_string());
    }
    let Some(ctx) = current_neighbors_and_ft(lua) else {
        return Ok("<CR>".to_string());
    };
    if should_expand_cr(ctx.neighbors) {
        Ok("<CR><C-o>O".to_string())
    } else {
        Ok("<CR>".to_string())
    }
}

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    let settings = AutopairsPlugin::settings(lua);
    let next = !settings.get(keys::ENABLED);
    settings.set(keys::ENABLED, next, true)?;
    let msg = if next {
        "autopairs: enabled"
    } else {
        "autopairs: disabled"
    };
    nvim::api(lua)?.notify_info(msg)
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<AutopairsState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let opts = lua.create_table_with_capacity(0, 3)?;
    opts.set("expr", true)?;
    opts.set("silent", true)?;

    for open in ['(', '[', '{', '"', '\'', '`'] {
        let lhs = open.to_string();
        opts.set("desc", format!("Autopair {lhs}"))?;
        api.keymap_set(
            "i",
            &lhs,
            lua.create_function(move |lua, ()| handle_open(lua, open))?,
            &opts,
        )?;
    }
    for close in [')', ']', '}'] {
        let lhs = close.to_string();
        opts.set("desc", format!("Autopair skip {lhs}"))?;
        api.keymap_set(
            "i",
            &lhs,
            lua.create_function(move |lua, ()| handle_close(lua, close))?,
            &opts,
        )?;
    }

    opts.set("desc", "Autopair delete pair")?;
    api.keymap_set(
        "i",
        "<BS>",
        lua.create_function(|lua, ()| handle_bs(lua))?,
        &opts,
    )?;
    opts.set("desc", "Autopair expand Enter")?;
    api.keymap_set(
        "i",
        "<CR>",
        lua.create_function(|lua, ()| handle_cr(lua))?,
        &opts,
    )?;
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    tbl.set("toggle", lua.create_function(|lua, ()| toggle(lua))?)?;
    Ok(tbl)
}
