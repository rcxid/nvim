//! Reusable modal confirmation dialog (`Confirm`) built on [`Popup`] and [`StyledLine`].

use std::{cell::Cell, rc::Rc};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::popup::{Popup, PopupOpts},
    layout::WinRect,
    renderer::PaneView,
};

/// Configuration options for opening a [`Confirm`] dialog.
#[derive(Debug, Clone)]
pub struct ConfirmOpts {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub cancel_label: String,
    pub default_confirm: bool,
    pub namespace: &'static str,
}

impl Default for ConfirmOpts {
    fn default() -> Self {
        Self {
            title: "Confirm".to_string(),
            message: "Are you sure?".to_string(),
            confirm_label: "Yes".to_string(),
            cancel_label: "No".to_string(),
            default_confirm: false,
            namespace: "nvim_core_confirm",
        }
    }
}

impl ConfirmOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = message.into();
        self
    }

    pub fn with_confirm_label(mut self, label: impl Into<String>) -> Self {
        self.confirm_label = label.into();
        self
    }

    pub fn with_cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel_label = label.into();
        self
    }

    pub fn default_confirm(mut self, default_confirm: bool) -> Self {
        self.default_confirm = default_confirm;
        self
    }
}

/// Modal yes/no confirmation popup handle.
#[derive(Debug, Clone)]
pub struct Confirm {
    popup: Popup,
}

fn compute_rect(
    lua: &Lua,
    message: &str,
    cancel_label: &str,
    confirm_label: &str,
) -> LuaResult<WinRect> {
    let api = nvim::api(lua)?;
    let ui_w = api.get_global_int(lua, "columns")?;
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    let ui_h = (lines - cmdheight - 1).max(6);

    let msg_len = message.chars().count();
    let buttons_len = cancel_label.chars().count() + confirm_label.chars().count() + 14;
    let content_w = msg_len.max(buttons_len).max(28) + 4;
    let max_w = usize::try_from((ui_w - 4).max(28)).unwrap_or(80);
    // safe: clamped to `28..=max_w` where `max_w <= ui_w`.
    let width = content_w.clamp(28, max_w) as i64;
    let height = 3;

    Ok(WinRect {
        row: ((ui_h - height) / 2).max(0),
        col: ((ui_w - width) / 2).max(0),
        width,
        height,
    })
}

fn render_confirm(
    lua: &Lua,
    popup: &Popup,
    message: &str,
    cancel_label: &str,
    confirm_label: &str,
    confirm_selected: bool,
) -> LuaResult<()> {
    let cancel_hl = if confirm_selected {
        "Comment"
    } else {
        "Search"
    };
    let confirm_hl = if confirm_selected {
        "WarningMsg"
    } else {
        "Comment"
    };

    let cancel_btn = format!(" [ {cancel_label} ] ");
    let confirm_btn = format!(" [ {confirm_label} ] ");
    let buttons = StyledLine::plain("  ")
        .push_styled(cancel_btn, cancel_hl)
        .push_plain("    ")
        .push_styled(confirm_btn, confirm_hl);

    let view = PaneView::from_lines(vec![
        StyledLine::plain(format!(" {message}")),
        StyledLine::empty(),
        buttons,
    ])
    .with_cursor_row(2);
    popup.set_view(lua, &view)
}

fn hide_cursor(lua: &Lua) -> LuaResult<Option<String>> {
    let api = nvim::api(lua)?;
    let prev = api.get_global_str(lua, "guicursor").ok();
    let vim: LuaTable = lua.globals().get("vim")?;
    let api_tbl: LuaTable = vim.get("api")?;
    let set_hl: LuaFunction = api_tbl.get("nvim_set_hl")?;
    let hl_opts = lua.create_table_with_capacity(0, 2)?;
    hl_opts.set("blend", 100)?;
    hl_opts.set("nocombine", true)?;
    let _ = set_hl.call::<()>((0, "NvimCoreHiddenCursor", hl_opts));
    let _ = api.set_global_option(lua, "guicursor", "a:block-NvimCoreHiddenCursor");
    Ok(prev)
}

fn restore_cursor(lua: &Lua, prev: &Option<String>) {
    if let Some(gc) = prev {
        if let Ok(api) = nvim::api(lua) {
            let _ = api.set_global_option(lua, "guicursor", gc.as_str());
        }
    }
}

impl Confirm {
    /// Open a centered confirmation dialog and invoke `on_confirm` if accepted.
    pub fn open(lua: &Lua, opts: ConfirmOpts, on_confirm: LuaFunction) -> LuaResult<Self> {
        let rect = compute_rect(lua, &opts.message, &opts.cancel_label, &opts.confirm_label)?;
        let mut popup_opts = PopupOpts::default()
            .with_title(opts.title)
            .focus(true)
            .cursorline(false);
        popup_opts.namespace = opts.namespace;
        let popup = Popup::open(lua, rect, popup_opts)?;

        let selected = Rc::new(Cell::new(opts.default_confirm));
        let closed = Rc::new(Cell::new(false));
        let prev_guicursor = hide_cursor(lua)?;
        let augroup =
            nvim::api(lua)?.create_augroup(lua, &format!("NvimCoreConfirm_{}", popup.buf), true)?;

        render_confirm(
            lua,
            &popup,
            &opts.message,
            &opts.cancel_label,
            &opts.confirm_label,
            selected.get(),
        )?;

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

        let accept = {
            let close_fn = close_only.clone();
            let on_confirm = on_confirm.clone();
            lua.create_function(move |_, ()| {
                close_fn.call::<()>(())?;
                on_confirm.call::<()>(())
            })?
        };

        let toggle = {
            let popup = popup.clone();
            let selected = Rc::clone(&selected);
            let message = opts.message.clone();
            let cancel_label = opts.cancel_label.clone();
            let confirm_label = opts.confirm_label.clone();
            lua.create_function(move |lua, ()| {
                let next = !selected.get();
                selected.set(next);
                render_confirm(lua, &popup, &message, &cancel_label, &confirm_label, next)
            })?
        };

        let submit = {
            let selected = Rc::clone(&selected);
            let close_fn = close_only.clone();
            lua.create_function(move |_, ()| {
                close_fn.call::<()>(())?;
                if selected.get() {
                    on_confirm.call::<()>(())?;
                }
                Ok(())
            })?
        };

        for lhs in ["h", "l", "<Left>", "<Right>", "<Tab>"] {
            popup.bind_keymap(lua, "n", lhs, toggle.clone())?;
        }
        for lhs in ["y", "Y"] {
            popup.bind_keymap(lua, "n", lhs, accept.clone())?;
        }
        for lhs in ["n", "N", "q", "<Esc>"] {
            popup.bind_keymap(lua, "n", lhs, close_only.clone())?;
        }
        popup.bind_keymap(lua, "n", "<CR>", submit)?;

        let win_id = popup.win;
        let close_opts = lua.create_table_with_capacity(0, 2)?;
        close_opts.set("group", augroup)?;
        close_opts.set(
            "callback",
            lua.create_function(move |_, ev: LuaTable| {
                let matched: Option<String> = ev.get("match")?;
                if matched.and_then(|s| s.parse::<i64>().ok()) == Some(win_id) {
                    close_only.call::<()>(())?;
                }
                Ok(())
            })?,
        )?;
        nvim::api(lua)?.create_autocmd("WinClosed", &close_opts)?;

        Ok(Self { popup })
    }

    /// Return the underlying [`Popup`] handle.
    pub fn popup(&self) -> &Popup {
        &self.popup
    }
}
