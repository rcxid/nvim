//! Multi-instance terminal UI supporting floating and bottom-split modes.

use mlua::prelude::*;
use nvim_sdk::{
    nvim,
    panel::{self, PanelEntry, PanelSlot},
    plugin::Plugin,
};
use nvim_ui::{
    components::{Confirm, ConfirmOpts, Popup, PopupOpts, Toast, viewport_rect},
    layout::WinRect,
};

use crate::{
    TerminalPlugin,
    config::keys,
    core::{TermInstance, TermManager, TermMode, resolve_shell, shell_label},
    picker,
};

pub(crate) struct TermSnapshot {
    pub instances: Vec<TermInstance>,
    pub active_id: Option<u64>,
}

struct TermState {
    manager: TermManager,
    win: Option<i64>,
    popup: Option<Popup>,
    mode: TermMode,
    augroup: Option<i64>,
    setup_done: bool,
}

impl Default for TermState {
    fn default() -> Self {
        Self {
            manager: TermManager::default(),
            win: None,
            popup: None,
            mode: TermMode::Float,
            augroup: None,
            setup_done: false,
        }
    }
}

pub(crate) fn default_mode(lua: &Lua) -> TermMode {
    TermMode::parse(&TerminalPlugin::settings(lua).get(keys::MODE))
}

fn float_rect(lua: &Lua) -> LuaResult<WinRect> {
    let settings = TerminalPlugin::settings(lua);
    let wr_pct = settings.get(keys::FLOAT_WIDTH).clamp(40, 100);
    let hr_pct = settings.get(keys::FLOAT_HEIGHT).clamp(30, 95);
    // safe: clamped integer percentages in `30..=100`.
    let wr = wr_pct as f64 / 100.0;
    let hr = hr_pct as f64 / 100.0;

    let vp = viewport_rect(lua)?;
    let rect = WinRect::centered(vp.width, vp.height, wr, hr);
    Ok(WinRect {
        row: rect.row.max(0),
        col: rect.col.max(0),
        width: rect.width.max(10),
        height: rect.height.max(4),
    })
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
    format!("Terminal: {} ({label}) [{idx}/{total}]", instance.name)
}

fn current_win_valid(lua: &Lua) -> LuaResult<Option<i64>> {
    let win = nvim::state_ref::<TermState>(lua)?.win;
    let Some(w) = win else {
        return Ok(None);
    };
    if nvim::api(lua)?.win_is_valid(w).unwrap_or(false) {
        Ok(Some(w))
    } else {
        let mut st = nvim::state_mut::<TermState>(lua)?;
        st.win = None;
        st.popup = None;
        drop(st);
        panel::unregister(lua, crate::PLUGIN_ID)?;
        Ok(None)
    }
}

fn hide_inner(lua: &Lua) -> LuaResult<()> {
    let (win, popup) = {
        let mut st = nvim::state_mut::<TermState>(lua)?;
        (st.win.take(), st.popup.take())
    };
    let api = nvim::api(lua)?;
    let _ = api.cmd("stopinsert");
    if let Some(p) = popup {
        p.close(lua)?;
    } else if let Some(w) = win {
        if api.win_is_valid(w).unwrap_or(false) {
            let _ = api.win_close(w, true);
        }
    }
    drop(api);
    panel::unregister(lua, crate::PLUGIN_ID)?;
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

fn set_bottom_winbar(lua: &Lua, win: i64, instance: &TermInstance) -> LuaResult<()> {
    let title = float_title(lua, instance).replace('%', "%%");
    nvim::api(lua)?.set_win_option(lua, win, "winbar", format!(" {title} "))
}

fn open_win_for_instance(lua: &Lua, instance: &TermInstance, mode: TermMode) -> LuaResult<i64> {
    if let Some(existing) = current_win_valid(lua)? {
        let cur_mode = nvim::state_ref::<TermState>(lua)?.mode;
        if cur_mode == mode {
            if mode == TermMode::Float {
                let maybe_popup = nvim::state_ref::<TermState>(lua)?.popup.clone();
                if let Some(mut popup) = maybe_popup {
                    popup.set_buf(lua, instance.buf)?;
                    let rect = float_rect(lua)?;
                    let title = float_title(lua, instance);
                    popup.set_rect_with_title(lua, rect, Some(title))?;
                    popup.focus(lua)?;
                    nvim::state_mut::<TermState>(lua)?.popup = Some(popup);
                    enter_terminal_insert(lua)?;
                    return Ok(existing);
                }
            } else {
                let api = nvim::api(lua)?;
                api.win_set_buf(existing, instance.buf)?;
                api.set_current_win(existing)?;
                drop(api);
                let h = bottom_height(lua);
                panel::register(
                    lua,
                    PanelEntry {
                        slot: PanelSlot::Bottom,
                        id: crate::PLUGIN_ID,
                        title: " Terminal",
                        win: existing,
                        buf: instance.buf,
                        fixed_size: h,
                    },
                )?;
                set_bottom_winbar(lua, existing, instance)?;
                enter_terminal_insert(lua)?;
                return Ok(existing);
            }
        }
        hide_inner(lua)?;
    }

    let (win, popup) = match mode {
        TermMode::Float => {
            let rect = float_rect(lua)?;
            let mut opts = PopupOpts::default()
                .with_title(float_title(lua, instance))
                .focus(true)
                .cursorline(false);
            opts.namespace = "nvim_core_terminal";
            let popup = Popup::attach_buf(lua, instance.buf, rect, opts)?;
            (popup.win, Some(popup))
        }
        TermMode::Bottom => {
            let editor_win = panel::find_center_win(lua)?;
            let api = nvim::api(lua)?;
            if let Some(w) = editor_win {
                api.set_current_win(w)?;
            } else {
                api.cmd("rightbelow vsplit")?;
            }
            api.cmd("belowright split")?;
            let w = api.get_current_win()?;
            api.win_set_buf(w, instance.buf)?;
            let h = bottom_height(lua);
            let _ = api.cmd(&format!("resize {h}"));
            configure_term_win(lua, w)?;
            drop(api);
            panel::register(
                lua,
                PanelEntry {
                    slot: PanelSlot::Bottom,
                    id: crate::PLUGIN_ID,
                    title: " Terminal",
                    win: w,
                    buf: instance.buf,
                    fixed_size: h,
                },
            )?;
            set_bottom_winbar(lua, w, instance)?;
            (w, None)
        }
    };

    let mut st = nvim::state_mut::<TermState>(lua)?;
    st.win = Some(win);
    st.popup = popup;
    st.mode = mode;
    drop(st);

    enter_terminal_insert(lua)?;
    Ok(win)
}

fn fn_line(lua: &Lua, expr: &str) -> LuaResult<i64> {
    nvim::api(lua)?.line(expr)
}

fn feed_noremap(lua: &Lua, keys: &str) -> LuaResult<()> {
    nvim::api(lua)?.feedkeys(keys, "n", false)
}

fn bind_term_keymaps(lua: &Lua, buf: i64) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let map_opts = lua.create_table_with_capacity(0, 3)?;
    map_opts.set("buffer", buf)?;
    map_opts.set("nowait", true)?;
    map_opts.set("silent", true)?;

    // Leave terminal mode back to normal mode cleanly with <Esc><Esc>.
    api.keymap_set(
        "t",
        "<Esc><Esc>",
        lua.create_function(|lua, ()| {
            let _ = nvim::api(lua)?.cmd("stopinsert");
            Ok(())
        })?,
        &map_opts,
    )?;

    // In terminal mode, only allow scrolling up when scrollback history exists (topline > 1).
    api.keymap_set(
        "t",
        "<ScrollWheelUp>",
        lua.create_function(|lua, ()| {
            if fn_line(lua, "w0")? > 1 {
                feed_noremap(lua, "<C-\\><C-n>3<C-y>")?;
            }
            Ok(())
        })?,
        &map_opts,
    )?;
    // Already at the bottom in terminal mode; ignore downward wheel events.
    api.keymap_set(
        "t",
        "<ScrollWheelDown>",
        lua.create_function(|_, ()| Ok(()))?,
        &map_opts,
    )?;

    // In normal mode, guard wheel scrolling so the cursor never jumps when there is no scrollback,
    // and return to terminal mode automatically once scrolled back to the bottom.
    api.keymap_set(
        "n",
        "<ScrollWheelUp>",
        lua.create_function(|lua, ()| {
            if fn_line(lua, "w0")? > 1 {
                feed_noremap(lua, "3<C-y>")?;
            }
            Ok(())
        })?,
        &map_opts,
    )?;
    api.keymap_set(
        "n",
        "<ScrollWheelDown>",
        lua.create_function(|lua, ()| {
            if fn_line(lua, "w$")? < fn_line(lua, "$")? {
                let api = nvim::api(lua)?;
                let _ = api.cmd("execute \"normal! 3\\<C-e>\"");
                if fn_line(lua, "w$")? >= fn_line(lua, "$")? {
                    let _ = api.cmd("startinsert");
                }
            }
            Ok(())
        })?,
        &map_opts,
    )?;
    Ok(())
}

pub(crate) fn spawn_instance(lua: &Lua, mode: TermMode) -> LuaResult<TermInstance> {
    let configured = TerminalPlugin::settings(lua).get(keys::SHELL);
    let api = nvim::api(lua)?;
    let nvim_shell = api.get_global_str(lua, "shell").unwrap_or_default();
    let cwd = api.getcwd()?;
    let shell = resolve_shell(&configured, &nvim_shell, cfg!(windows));
    let buf = api.create_buf(false, true)?;
    api.set_buf_option(lua, buf, "bufhidden", "hide")?;
    api.set_buf_option(lua, buf, "swapfile", false)?;
    drop(api);

    bind_term_keymaps(lua, buf)?;

    let instance = nvim::state_mut::<TermState>(lua)?
        .manager
        .add(buf, shell.clone(), cwd.clone());

    open_win_for_instance(lua, &instance, mode)?;

    // Start shell inside the newly attached terminal buffer.
    let opts = lua.create_table_with_capacity(0, 2)?;
    opts.set("cwd", cwd)?;
    opts.set(
        "on_exit",
        lua.create_function(move |lua, ()| {
            let removed = nvim::state_mut::<TermState>(lua)?
                .manager
                .remove_by_buf(buf);
            if let Some(inst) = removed {
                finalize_removed_instance(lua, &inst)?;
            }
            Ok(())
        })?,
    )?;
    let _ = nvim::api(lua)?.termopen(shell.as_str(), &opts)?;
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

fn wipe_buf(lua: &Lua, buf: i64) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    if api.buf_is_valid(buf).unwrap_or(false) {
        let _ = api.cmd(&format!("silent! bwipeout! {buf}"));
    }
    Ok(())
}

fn finalize_removed_instance(lua: &Lua, inst: &TermInstance) -> LuaResult<()> {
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

    wipe_buf(lua, inst.buf)
}

fn kill_instance_now(lua: &Lua, id: u64) -> LuaResult<()> {
    let removed = nvim::state_mut::<TermState>(lua)?.manager.remove_by_id(id);
    let Some(inst) = removed else {
        return Ok(());
    };
    finalize_removed_instance(lua, &inst)?;
    Toast::info(lua, &format!("Closed {}", inst.name))
}

pub(crate) fn instances_snapshot(lua: &Lua) -> LuaResult<TermSnapshot> {
    let st = nvim::state_ref::<TermState>(lua)?;
    Ok(TermSnapshot {
        instances: st.manager.instances().to_vec(),
        active_id: st.manager.active().map(|t| t.id),
    })
}

pub(crate) fn activate_instance(lua: &Lua, id: u64) -> LuaResult<()> {
    if let Some(inst) = nvim::state_mut::<TermState>(lua)?.manager.set_active(id) {
        let mode = nvim::state_ref::<TermState>(lua)?.mode;
        open_win_for_instance(lua, &inst, mode)?;
    }
    Ok(())
}

pub(crate) fn confirm_close_instance(lua: &Lua, id: u64) -> LuaResult<()> {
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
    for inst in drained {
        wipe_buf(lua, inst.buf)?;
    }
    Ok(())
}

pub(crate) fn setup_inner(lua: &Lua) -> LuaResult<()> {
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
            let (popup, mode, active) = {
                let st = nvim::state_ref::<TermState>(lua)?;
                (st.popup.clone(), st.mode, st.manager.active().cloned())
            };
            if mode != TermMode::Float {
                return Ok(());
            }
            let (Some(mut popup), Some(inst)) = (popup, active) else {
                return Ok(());
            };
            if !popup.is_valid(lua).unwrap_or(false) {
                return Ok(());
            }
            let rect = float_rect(lua)?;
            let title = float_title(lua, &inst);
            popup.set_rect_with_title(lua, rect, Some(title))?;
            nvim::state_mut::<TermState>(lua)?.popup = Some(popup);
            Ok(())
        })?,
    )?;
    api.create_autocmd("VimResized", &resize_opts)?;

    nvim::state_mut::<TermState>(lua)?.augroup = Some(augroup);
    Ok(())
}

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    let mode = default_mode(lua);
    toggle_mode(lua, mode)
}

pub fn toggle_float(lua: &Lua) -> LuaResult<()> {
    toggle_mode(lua, TermMode::Float)
}

pub fn toggle_bottom(lua: &Lua) -> LuaResult<()> {
    toggle_mode(lua, TermMode::Bottom)
}

pub fn new_instance(lua: &Lua, mode_arg: Option<&str>) -> LuaResult<()> {
    setup_inner(lua)?;
    let mode = mode_arg.map_or_else(|| default_mode(lua), TermMode::parse);
    let _ = spawn_instance(lua, mode)?;
    Ok(())
}

pub fn next_instance(lua: &Lua) -> LuaResult<()> {
    cycle_instance(lua, 1)
}

pub fn prev_instance(lua: &Lua) -> LuaResult<()> {
    cycle_instance(lua, -1)
}

pub fn list_instances(lua: &Lua) -> LuaResult<()> {
    picker::open(lua)
}

pub fn close_active(lua: &Lua) -> LuaResult<()> {
    close_active_confirm(lua)
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("toggle", lua.create_function(|lua, ()| toggle(lua))?)?;
    tbl.set(
        "toggle_float",
        lua.create_function(|lua, ()| toggle_float(lua))?,
    )?;
    tbl.set(
        "toggle_bottom",
        lua.create_function(|lua, ()| toggle_bottom(lua))?,
    )?;
    tbl.set(
        "new",
        lua.create_function(|lua, mode_arg: Option<String>| {
            new_instance(lua, mode_arg.as_deref())
        })?,
    )?;
    tbl.set("next", lua.create_function(|lua, ()| next_instance(lua))?)?;
    tbl.set("prev", lua.create_function(|lua, ()| prev_instance(lua))?)?;
    tbl.set("list", lua.create_function(|lua, ()| list_instances(lua))?)?;
    tbl.set("hide", lua.create_function(|lua, ()| hide_inner(lua))?)?;
    tbl.set("close", lua.create_function(|lua, ()| close_active(lua))?)?;
    tbl.set(
        "close_all",
        lua.create_function(|lua, ()| close_all_inner(lua))?,
    )?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    Ok(tbl)
}
