//! Reusable modal real-time keymap capture dialog (`KeymapCapture`) built on [`Popup`].

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::popup::{Popup, PopupOpts, hide_cursor, restore_cursor, viewport_rect},
    layout::WinRect,
    renderer::PaneView,
};

const FOOTER_HINT: &str = " <CR> save  <BS> clear  <Esc> cancel";

/// Configuration options for opening a [`KeymapCapture`] dialog.
#[derive(Debug, Clone)]
pub struct KeymapCaptureOpts {
    pub title: String,
    pub current: Vec<String>,
    pub namespace: &'static str,
}

impl Default for KeymapCaptureOpts {
    fn default() -> Self {
        Self {
            title: "Capture Keymap".to_string(),
            current: Vec::new(),
            namespace: "nvim_core_keymap_capture",
        }
    }
}

impl KeymapCaptureOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn with_current(mut self, current: Vec<String>) -> Self {
        self.current = current;
        self
    }
}

/// Handle to an open [`KeymapCapture`] floating dialog.
#[derive(Debug, Clone)]
pub struct KeymapCapture {
    popup: Popup,
}

fn format_keys(keys: &[String]) -> String {
    if keys.is_empty() {
        "(unbound)".to_string()
    } else {
        keys.join("")
    }
}

fn compute_rect(lua: &Lua, title: &str) -> LuaResult<WinRect> {
    let vp = viewport_rect(lua)?;
    let content_w = FOOTER_HINT
        .chars()
        .count()
        .max(title.chars().count() + 6)
        .max(42)
        + 2;
    let max_w = usize::try_from((vp.width - 4).max(36)).unwrap_or(64);
    // safe: clamped to `36..=max_w` where `max_w <= vp.width`.
    let width = content_w.clamp(36, max_w) as i64;
    let height = 4;
    Ok(WinRect {
        row: ((vp.height - height) / 2).max(0),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    })
}

fn render_capture(
    lua: &Lua,
    popup: &Popup,
    current: &[String],
    captured: &[String],
    cleared: bool,
) -> LuaResult<()> {
    let cur_str = format_keys(current);
    let cap_line = if cleared {
        StyledLine::plain("  Captured: ").push_styled("(cleared - <CR> to unbind)", "WarningMsg")
    } else if captured.is_empty() {
        StyledLine::plain("  Captured: ").push_styled("(press any key...)", "Comment")
    } else {
        StyledLine::plain("  Captured: ").push_styled(format!(" {} ", captured.join("")), "Search")
    };

    let view = PaneView::from_lines(vec![
        StyledLine::plain("  Current:  ").push_styled(cur_str, "Title"),
        cap_line,
        StyledLine::empty(),
        StyledLine::styled(FOOTER_HINT, "Comment"),
    ])
    .with_cursor_row(1);
    popup.set_view(lua, &view)
}

fn capture_next_key(lua: &Lua) -> LuaResult<String> {
    let vim: LuaTable = lua.globals().get("vim")?;
    let fn_tbl: LuaTable = vim.get("fn")?;
    let getcharstr: LuaFunction = fn_tbl.get("getcharstr")?;
    let keytrans: LuaFunction = fn_tbl.get("keytrans")?;
    let raw: String = getcharstr.call(())?;
    let translated: String = keytrans.call(raw)?;
    Ok(translated)
}

fn run_capture_loop(
    lua: &Lua,
    popup: Popup,
    current: Vec<String>,
    captured: Rc<RefCell<Vec<String>>>,
    cleared: Rc<Cell<bool>>,
    closed: Rc<Cell<bool>>,
    close_fn: LuaFunction,
    on_confirm: LuaFunction,
) -> LuaResult<()> {
    let vim: LuaTable = lua.globals().get("vim")?;
    let schedule: LuaFunction = vim.get("schedule")?;
    let step = lua.create_function(move |lua, ()| {
        loop {
            if closed.get() || !popup.is_valid(lua).unwrap_or(false) {
                break;
            }
            let _ = nvim::api(lua)?.cmd("redraw");
            let Ok(key) = capture_next_key(lua) else {
                let _ = close_fn.call::<()>(());
                break;
            };
            if closed.get() {
                break;
            }

            match key.as_str() {
                "<Esc>" => {
                    let _ = close_fn.call::<()>(());
                    break;
                }
                "<CR>" => {
                    let result = if cleared.get() {
                        Vec::new()
                    } else {
                        let chord = captured.borrow().join("");
                        if chord.is_empty() {
                            current.clone()
                        } else {
                            vec![chord]
                        }
                    };
                    let _ = close_fn.call::<()>(());
                    let seq = lua.create_sequence_from(result)?;
                    on_confirm.call::<()>(seq)?;
                    break;
                }
                "<BS>" | "<Del>" => {
                    captured.borrow_mut().clear();
                    cleared.set(true);
                    render_capture(lua, &popup, &current, &[], true)?;
                }
                "" => continue,
                other => {
                    cleared.set(false);
                    captured.borrow_mut().push(other.to_string());
                    render_capture(lua, &popup, &current, &captured.borrow(), false)?;
                }
            }
        }
        Ok(())
    })?;
    schedule.call::<()>(step)
}

impl KeymapCapture {
    /// Open a centered real-time keymap capture dialog.
    /// Invokes `on_confirm(keys: string[])` when saved with `<CR>`.
    pub fn open(lua: &Lua, opts: KeymapCaptureOpts, on_confirm: LuaFunction) -> LuaResult<Self> {
        let rect = compute_rect(lua, &opts.title)?;
        let mut popup_opts = PopupOpts::default()
            .with_title(opts.title)
            .focus(true)
            .cursorline(false);
        popup_opts.namespace = opts.namespace;
        let popup = Popup::open(lua, rect, popup_opts)?;

        let captured = Rc::new(RefCell::new(Vec::new()));
        let cleared = Rc::new(Cell::new(false));
        let closed = Rc::new(Cell::new(false));
        let prev_guicursor = hide_cursor(lua)?;
        let augroup = nvim::api(lua)?.create_augroup(
            lua,
            &format!("NvimCoreKeymapCapture_{}", popup.buf),
            true,
        )?;

        render_capture(lua, &popup, &opts.current, &[], false)?;

        let close_only = {
            let popup = popup.clone();
            let closed = Rc::clone(&closed);
            lua.create_function(move |lua, ()| {
                if closed.replace(true) {
                    return Ok(());
                }
                restore_cursor(lua, &prev_guicursor);
                if let Ok(api) = nvim::api(lua) {
                    let _ = api.del_augroup_by_id(augroup);
                }
                popup.close(lua)
            })?
        };

        let win_id = popup.win;
        let close_for_ev = close_only.clone();
        let win_closed_cb = lua.create_function(move |_, ev: LuaTable| {
            let matched: Option<String> = ev.get("match")?;
            if matched.and_then(|s| s.parse::<i64>().ok()) == Some(win_id) {
                close_for_ev.call::<()>(())?;
            }
            Ok(())
        })?;
        let ev_opts = lua.create_table_with_capacity(0, 2)?;
        ev_opts.set("group", augroup)?;
        ev_opts.set("callback", win_closed_cb)?;
        nvim::api(lua)?.create_autocmd("WinClosed", &ev_opts)?;

        run_capture_loop(
            lua,
            popup.clone(),
            opts.current,
            captured,
            cleared,
            closed,
            close_only,
            on_confirm,
        )?;

        Ok(Self { popup })
    }

    /// Close this dialog if it is still open.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        self.popup.close(lua)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_keys_handles_empty_and_multiple() {
        assert_eq!(format_keys(&[]), "(unbound)");
        assert_eq!(format_keys(&["<C-\\>".to_string()]), "<C-\\>");
    }
}
