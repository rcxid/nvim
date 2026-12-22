//! Multi-instance terminal UI supporting floating and bottom-split modes.

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    components::{Confirm, ConfirmOpts, Menu, MenuOpts, Toast},
    layout::WinRect,
};

use crate::{
    TerminalPlugin,
    config::keys,
    core::{TermInstance, TermManager, TermMode, resolve_shell, shell_label},
};

struct TermState {
    manager: TermManager,
    win: Option<i64>,
    mode: TermMode,
    augroup: Option<i64>,
    setup_done: bool,
}

impl Default for TermState {
    fn default() -> Self {
        Self {
            manager: TermManager::default(),
            win: None,
            mode: TermMode::Float,
            augroup: None,
            setup_done: false,
        }
    }
}

struct PickerState {
    menu: Option<Menu>,
    ids: Vec<u64>,
    augroup: Option<i64>,
}

impl Default for PickerState {
    fn default() -> Self {
        Self {
            menu: None,
            ids: Vec::new(),
            augroup: None,
        }
    }
}

fn default_mode(lua: &Lua) -> TermMode {
    TermMode::parse(&TerminalPlugin::settings(lua).get(keys::MODE))
}

fn float_rect(lua: &Lua) -> LuaResult<WinRect> {
    let settings = TerminalPlugin::settings(lua);
    let wr_pct = settings.get(keys::FLOAT_WIDTH).clamp(40, 100);
    let hr_pct = settings.get(keys::FLOAT_HEIGHT).clamp(30, 95);
    // safe: clamped integer percentages in `30..=100`.
    let wr = wr_pct as f64 / 100.0;
    let hr = hr_pct as f64 / 100.0;

    let api = nvim::api(lua)?;
    let ui_w = api.get_global_int(lua, "columns")?;
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    let ui_h = (lines - cmdheight - 1).max(6);
    Ok(WinRect::centered(ui_w, ui_h, wr, hr))
}

fn bottom_height(lua: &Lua) -> i64 {
    TerminalPlugin::settings(lua)
        .get(keys::BOTTOM_HEIGHT)
        .clamp(5, 40)
}

fn float_title(lua: &Lua, instance: &TermInstance) -> String {
    let label = shell_label(&instance.shell);
    let (idx, total) = nvim::state_ref::<TermState>(lua)
        .ok()
        .map(|st| {
            let pos = st
                .manager
                .instances()
                .iter()
                .position(|t| t.id == instance.id)
                .map_or(1, |i| i + 1);
            (pos, st.manager.instances().len().max(1))
        })
        .unwrap_or((1, 1));
    format!(" Terminal: {} ({label}) [{idx}/{total}] ", instance.name)
}

fn current_win_valid(lua: &Lua) -> LuaResult<Option<i64>> {
    let win = nvim::state_ref::<TermState>(lua)?.win;
    let Some(w) = win else {
        return Ok(None);
    };
    if nvim::api(lua)?.win_is_valid(w).unwrap_or(false) {
        Ok(Some(w))
    } else {
        nvim::state_mut::<TermState>(lua)?.win = None;
        Ok(None)
    }
}

fn hide_inner(lua: &Lua) -> LuaResult<()> {
    let win = nvim::state_mut::<TermState>(lua)?.win.take();
    let api = nvim::api(lua)?;
    let _ = api.cmd("stopinsert");
    if let Some(w) = win {
        if api.win_is_valid(w).unwrap_or(false) {
            let _ = api.win_close(w, true);
        }
    }
    Ok(())
}

fn enter_terminal_insert(lua: &Lua) -> LuaResult<()> {
    if TerminalPlugin::settings(lua).get(keys::START_INSERT) {
        let _ = nvim::api(lua)?.cmd("startinsert");
    }
    Ok(())
}

fn configure_term_win(lua: &Lua, win: i64) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    api.set_win_option(lua, win, "number", false)?;
    api.set_win_option(lua, win, "relativenumber", false)?;
    api.set_win_option(lua, win, "signcolumn", "no")?;
    api.set_win_option(lua, win, "cursorline", false)?;
    Ok(())
}

fn open_win_for_instance(lua: &Lua, instance: &TermInstance, mode: TermMode) -> LuaResult<i64> {
    if let Some(existing) = current_win_valid(lua)? {
        let cur_mode = nvim::state_ref::<TermState>(lua)?.mode;
        if cur_mode == mode {
            let api = nvim::api(lua)?;
            api.win_set_buf(existing, instance.buf)?;
            if mode == TermMode::Float {
                let rect = float_rect(lua)?;
                let cfg = lua.create_table_with_capacity(0, 8)?;
                cfg.set("relative", "editor")?;
                cfg.set("row", rect.row)?;
                cfg.set("col", rect.col)?;
                cfg.set("width", rect.width)?;
                cfg.set("height", rect.height)?;
                cfg.set("title", float_title(lua, instance))?;
                cfg.set("title_pos", "left")?;
                let _ = api.win_set_config(existing, &cfg);
            }
            api.set_current_win(existing)?;
            enter_terminal_insert(lua)?;
            return Ok(existing);
        }
        hide_inner(lua)?;
    }

    let win = match mode {
        TermMode::Float => {
            let rect = float_rect(lua)?;
            let cfg = lua.create_table_with_capacity(0, 9)?;
            cfg.set("relative", "editor")?;
            cfg.set("row", rect.row.max(0))?;
            cfg.set("col", rect.col.max(0))?;
            cfg.set("width", rect.width.max(10))?;
            cfg.set("height", rect.height.max(4))?;
            cfg.set("style", "minimal")?;
            cfg.set("border", "rounded")?;
            cfg.set("title", float_title(lua, instance))?;
            cfg.set("title_pos", "left")?;
            let api = nvim::api(lua)?;
            let w = api.open_win(instance.buf, true, &cfg)?;
            api.set_win_option(
                lua,
                w,
                "winhighlight",
                "NormalFloat:Normal,FloatBorder:Normal,FloatTitle:Title",
            )?;
            configure_term_win(lua, w)?;
            w
        }
        TermMode::Bottom => {
            let api = nvim::api(lua)?;
            if let Some(editor_win) = api.find_editor_win(lua, None)? {
                api.set_current_win(editor_win)?;
            } else {
                api.cmd("rightbelow vsplit")?;
            }
            api.cmd("belowright split")?;
            let w = api.get_current_win()?;
            api.win_set_buf(w, instance.buf)?;
            let h = bottom_height(lua);
            let _ = api.cmd(&format!("resize {h}"));
            configure_term_win(lua, w)?;
            w
        }
    };

    let mut st = nvim::state_mut::<TermState>(lua)?;
    st.win = Some(win);
    st.mode = mode;
    drop(st);

    enter_terminal_insert(lua)?;
    Ok(win)
}

fn spawn_instance(lua: &Lua, mode: TermMode) -> LuaResult<TermInstance> {
    let configured = TerminalPlugin::settings(lua).get(keys::SHELL);
    let api = nvim::api(lua)?;
    let nvim_shell = api.get_global_str(lua, "shell").unwrap_or_default();
    let cwd = api.getcwd()?;
    let shell = resolve_shell(&configured, &nvim_shell, cfg!(windows));
    let buf = api.create_buf(false, true)?;
    api.set_buf_option(lua, buf, "bufhidden", "hide")?;
    api.set_buf_option(lua, buf, "swapfile", false)?;

    // Leave terminal mode back to normal mode cleanly with <Esc><Esc>.
    let map_opts = lua.create_table_with_capacity(0, 2)?;
    map_opts.set("buffer", buf)?;
    map_opts.set("silent", true)?;
    api.keymap_set(
        "t",
        "<Esc><Esc>",
        lua.create_function(|lua, ()| {
            let _ = nvim::api(lua)?.cmd("stopinsert");
            Ok(())
        })?,
        &map_opts,
    )?;
    drop(api);

    let instance = nvim::state_mut::<TermState>(lua)?
        .manager
        .add(buf, shell.clone(), cwd.clone());

    open_win_for_instance(lua, &instance, mode)?;

    // Start shell inside the newly attached terminal buffer.
    let vim: LuaTable = lua.globals().get("vim")?;
    let fn_tbl: LuaTable = vim.get("fn")?;
    let termopen: LuaFunction = fn_tbl.get("termopen")?;
    let opts = lua.create_table_with_capacity(0, 2)?;
    opts.set("cwd", cwd)?;
    opts.set(
        "on_exit",
        lua.create_function(move |lua, ()| {
            let removed = nvim::state_mut::<TermState>(lua)?
                .manager
                .remove_by_buf(buf);
            if let Some(inst) = removed {
                let win = nvim::state_ref::<TermState>(lua)?.win;
                let api = nvim::api(lua)?;
                if let Some(w) = win {
                    if api.win_is_valid(w).unwrap_or(false) && api.win_get_buf(w).ok() == Some(buf)
                    {
                        if let Some(next) = nvim::state_ref::<TermState>(lua)?.manager.active() {
                            let next_buf = next.buf;
                            let _ = api.win_set_buf(w, next_buf);
                        } else {
                            let _ = hide_inner(lua);
                        }
                    }
                }
                if api.buf_is_valid(inst.buf).unwrap_or(false) {
                    let _ = api.cmd(&format!("silent! bwipeout! {}", inst.buf));
                }
            }
            Ok(())
        })?,
    )?;
    let _ = termopen.call::<i64>((shell.as_str(), opts))?;
    enter_terminal_insert(lua)?;
    Ok(instance)
}

fn ensure_active_or_spawn(lua: &Lua, mode: TermMode) -> LuaResult<()> {
    let existing = nvim::state_ref::<TermState>(lua)?.manager.active().cloned();

    if let Some(inst) = existing {
        if nvim::api(lua)?.buf_is_valid(inst.buf).unwrap_or(false) {
            open_win_for_instance(lua, &inst, mode)?;
            return Ok(());
        }
        nvim::state_mut::<TermState>(lua)?
            .manager
            .remove_by_id(inst.id);
    }

    let _ = spawn_instance(lua, mode)?;
    Ok(())
}

fn toggle_mode(lua: &Lua, mode: TermMode) -> LuaResult<()> {
    setup_inner(lua)?;
    if current_win_valid(lua)?.is_some() {
        let cur_mode = nvim::state_ref::<TermState>(lua)?.mode;
        if cur_mode == mode {
            return hide_inner(lua);
        }
    }
    ensure_active_or_spawn(lua, mode)
}

fn cycle_instance(lua: &Lua, delta: isize) -> LuaResult<()> {
    setup_inner(lua)?;
    let next = nvim::state_mut::<TermState>(lua)?.manager.cycle(delta);
    let Some(inst) = next else {
        return Toast::info(lua, "No active terminal instances");
    };
    let mode = nvim::state_ref::<TermState>(lua)?.mode;
    open_win_for_instance(lua, &inst, mode)?;
    Ok(())
}

fn kill_instance_now(lua: &Lua, id: u64) -> LuaResult<()> {
    let removed = nvim::state_mut::<TermState>(lua)?.manager.remove_by_id(id);
    let Some(inst) = removed else {
        return Ok(());
    };
    let next_active = nvim::state_ref::<TermState>(lua)?.manager.active().cloned();
    let cur_win = current_win_valid(lua)?;
    let mode = nvim::state_ref::<TermState>(lua)?.mode;

    if let Some(w) = cur_win {
        if let Some(next) = next_active {
            if nvim::api(lua)?.win_get_buf(w).ok() == Some(inst.buf) {
                let _ = open_win_for_instance(lua, &next, mode);
            }
        } else {
            hide_inner(lua)?;
        }
    }

    let api = nvim::api(lua)?;
    if api.buf_is_valid(inst.buf).unwrap_or(false) {
        let _ = api.cmd(&format!("silent! bwipeout! {}", inst.buf));
    }
    Toast::info(lua, &format!("Closed {}", inst.name))
}

fn confirm_close_instance(lua: &Lua, id: u64) -> LuaResult<()> {
    let maybe_inst = nvim::state_ref::<TermState>(lua)?
        .manager
        .instances()
        .iter()
        .find(|t| t.id == id)
        .cloned();
    let Some(inst) = maybe_inst else {
        return Ok(());
    };
    let on_confirm = lua.create_function(move |lua, ()| kill_instance_now(lua, id))?;
    Confirm::open(
        lua,
        ConfirmOpts::default()
            .with_title("Close Terminal")
            .with_message(format!(
                "Close {} ({})? Running process will terminate.",
                inst.name,
                shell_label(&inst.shell)
            ))
            .with_confirm_label("Close")
            .with_cancel_label("Cancel"),
        on_confirm,
    )?;
    Ok(())
}

fn close_active_confirm(lua: &Lua) -> LuaResult<()> {
    let active = nvim::state_ref::<TermState>(lua)?.manager.active().cloned();
    let Some(inst) = active else {
        return hide_inner(lua);
    };
    confirm_close_instance(lua, inst.id)
}

fn close_all_inner(lua: &Lua) -> LuaResult<()> {
    let _ = hide_inner(lua);
    let drained = nvim::state_mut::<TermState>(lua)?.manager.clear();
    let api = nvim::api(lua)?;
    for inst in drained {
        if api.buf_is_valid(inst.buf).unwrap_or(false) {
            let _ = api.cmd(&format!("silent! bwipeout! {}", inst.buf));
        }
    }
    Ok(())
}

fn close_picker(lua: &Lua) -> LuaResult<()> {
    let (menu, augroup) = {
        let mut st = nvim::state_mut::<PickerState>(lua)?;
        st.ids.clear();
        (st.menu.take(), st.augroup.take())
    };
    if let Some(group) = augroup {
        if let Ok(api) = nvim::api(lua) {
            let _ = api.del_augroup_by_id(group);
        }
    }
    if let Some(m) = menu {
        m.close(lua)?;
    }
    Ok(())
}

fn open_list_inner(lua: &Lua) -> LuaResult<()> {
    setup_inner(lua)?;
    let _ = close_picker(lua);

    let (instances, active_id) = {
        let st = nvim::state_ref::<TermState>(lua)?;
        (
            st.manager.instances().to_vec(),
            st.manager.active().map(|t| t.id),
        )
    };
    if instances.is_empty() {
        return Toast::info(lua, "No active terminal instances");
    }

    let api = nvim::api(lua)?;
    let ui_w = api.get_global_int(lua, "columns")?;
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    let ui_h = (lines - cmdheight - 1).max(6);
    let width = 56.min((ui_w - 4).max(30));
    let height = 10.min((ui_h - 4).max(4));
    let rect = WinRect {
        row: ((ui_h - height) / 2).max(0),
        col: ((ui_w - width) / 2).max(0),
        width,
        height,
    };

    let menu = Menu::open(
        lua,
        rect,
        MenuOpts::default().with_title("Terminals").focus(true),
    )?;
    let augroup = api.create_augroup(lua, "NvimCoreTerminalPicker", true)?;
    drop(api);

    let mut styled_lines = Vec::with_capacity(instances.len());
    let mut ids = Vec::with_capacity(instances.len());
    let mut initial_row = 1;
    for (idx, inst) in instances.iter().enumerate() {
        let is_active = Some(inst.id) == active_id;
        if is_active {
            initial_row = idx + 1;
        }
        let marker = if is_active { "▸ " } else { "  " };
        let line = StyledLine::plain(marker)
            .push_styled(
                inst.name.clone(),
                if is_active { "Title" } else { "Normal" },
            )
            .push_styled(
                format!("  ({})  {}", shell_label(&inst.shell), inst.cwd),
                "Comment",
            );
        styled_lines.push(line);
        ids.push(inst.id);
    }

    menu.set_items(lua, styled_lines, Some(initial_row))?;

    let menu_select = menu.clone();
    menu.bind_keymap(
        lua,
        "n",
        "<CR>",
        lua.create_function(move |lua, ()| {
            let row = menu_select.selected_row(lua)?;
            let id = nvim::state_ref::<PickerState>(lua)?
                .ids
                .get(row.saturating_sub(1))
                .copied();
            close_picker(lua)?;
            if let Some(id) = id {
                if let Some(inst) = nvim::state_mut::<TermState>(lua)?.manager.set_active(id) {
                    let mode = nvim::state_ref::<TermState>(lua)?.mode;
                    open_win_for_instance(lua, &inst, mode)?;
                }
            }
            Ok(())
        })?,
    )?;
    menu.bind_keymap(
        lua,
        "n",
        "n",
        lua.create_function(|lua, ()| {
            close_picker(lua)?;
            let mode = default_mode(lua);
            let _ = spawn_instance(lua, mode)?;
            Ok(())
        })?,
    )?;
    let menu_del = menu.clone();
    menu.bind_keymap(
        lua,
        "n",
        "d",
        lua.create_function(move |lua, ()| {
            let row = menu_del.selected_row(lua)?;
            let id = nvim::state_ref::<PickerState>(lua)?
                .ids
                .get(row.saturating_sub(1))
                .copied();
            close_picker(lua)?;
            if let Some(id) = id {
                confirm_close_instance(lua, id)?;
            }
            Ok(())
        })?,
    )?;
    for lhs in ["q", "<Esc>"] {
        menu.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(|lua, ()| close_picker(lua))?,
        )?;
    }

    let mut st = nvim::state_mut::<PickerState>(lua)?;
    st.menu = Some(menu);
    st.ids = ids;
    st.augroup = Some(augroup);
    Ok(())
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<TermState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let augroup = api.create_augroup(lua, "NvimCoreTerminal", true)?;

    // Automatically terminate all terminal instances on Neovim exit.
    let leave_opts = lua.create_table_with_capacity(0, 2)?;
    leave_opts.set("group", augroup)?;
    leave_opts.set(
        "callback",
        lua.create_function(|lua, ()| close_all_inner(lua))?,
    )?;
    api.create_autocmd("VimLeavePre", &leave_opts)?;

    // Reflow floating terminal window on terminal resize.
    let resize_opts = lua.create_table_with_capacity(0, 2)?;
    resize_opts.set("group", augroup)?;
    resize_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let (win, mode, active) = {
                let st = nvim::state_ref::<TermState>(lua)?;
                (st.win, st.mode, st.manager.active().cloned())
            };
            if mode != TermMode::Float {
                return Ok(());
            }
            let (Some(w), Some(inst)) = (win, active) else {
                return Ok(());
            };
            let api = nvim::api(lua)?;
            if !api.win_is_valid(w).unwrap_or(false) {
                return Ok(());
            }
            let rect = float_rect(lua)?;
            let cfg = lua.create_table_with_capacity(0, 8)?;
            cfg.set("relative", "editor")?;
            cfg.set("row", rect.row)?;
            cfg.set("col", rect.col)?;
            cfg.set("width", rect.width)?;
            cfg.set("height", rect.height)?;
            cfg.set("title", float_title(lua, &inst))?;
            cfg.set("title_pos", "left")?;
            let _ = api.win_set_config(w, &cfg);
            Ok(())
        })?,
    )?;
    api.create_autocmd("VimResized", &resize_opts)?;

    nvim::state_mut::<TermState>(lua)?.augroup = Some(augroup);
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "toggle",
        lua.create_function(|lua, ()| {
            let mode = default_mode(lua);
            toggle_mode(lua, mode)
        })?,
    )?;
    tbl.set(
        "toggle_float",
        lua.create_function(|lua, ()| toggle_mode(lua, TermMode::Float))?,
    )?;
    tbl.set(
        "toggle_bottom",
        lua.create_function(|lua, ()| toggle_mode(lua, TermMode::Bottom))?,
    )?;
    tbl.set(
        "new",
        lua.create_function(|lua, mode_arg: Option<String>| {
            setup_inner(lua)?;
            let mode = mode_arg
                .as_deref()
                .map_or_else(|| default_mode(lua), TermMode::parse);
            let _ = spawn_instance(lua, mode)?;
            Ok(())
        })?,
    )?;
    tbl.set(
        "next",
        lua.create_function(|lua, ()| cycle_instance(lua, 1))?,
    )?;
    tbl.set(
        "prev",
        lua.create_function(|lua, ()| cycle_instance(lua, -1))?,
    )?;
    tbl.set("list", lua.create_function(|lua, ()| open_list_inner(lua))?)?;
    tbl.set("hide", lua.create_function(|lua, ()| hide_inner(lua))?)?;
    tbl.set(
        "close",
        lua.create_function(|lua, ()| close_active_confirm(lua))?,
    )?;
    tbl.set(
        "close_all",
        lua.create_function(|lua, ()| close_all_inner(lua))?,
    )?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    Ok(tbl)
}
