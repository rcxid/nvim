//! Selectable list component (`Menu`) built on [`Popup`] and [`PaneView`].

use std::{cell::Cell, rc::Rc};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::popup::{Popup, PopupOpts, hide_cursor, restore_cursor, viewport_rect},
    layout::WinRect,
    renderer::PaneView,
};

const SELECT_FOOTER: &str = " j/k move  <CR> save  q esc";

/// Configuration options for opening a [`Menu`].
#[derive(Debug, Clone)]
pub struct MenuOpts {
    pub title: Option<String>,
    pub focus: bool,
    pub namespace: &'static str,
}

impl Default for MenuOpts {
    fn default() -> Self {
        Self {
            title: None,
            focus: true,
            namespace: "nvim_core_menu",
        }
    }
}

impl MenuOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn focus(mut self, focus: bool) -> Self {
        self.focus = focus;
        self
    }
}

/// Selectable floating list pane backed by a cursorline-enabled [`Popup`].
#[derive(Debug, Clone)]
pub struct Menu {
    popup: Popup,
}

impl Menu {
    /// Open a selectable menu floating window at `rect`.
    pub fn open(lua: &Lua, rect: WinRect, opts: MenuOpts) -> LuaResult<Self> {
        let mut popup_opts = PopupOpts::default().focus(opts.focus).cursorline(true);
        popup_opts.namespace = opts.namespace;
        if let Some(title) = opts.title {
            popup_opts = popup_opts.with_title(title);
        }
        let popup = Popup::open(lua, rect, popup_opts)?;
        Ok(Self { popup })
    }

    /// Return the underlying [`Popup`] handle.
    pub fn popup(&self) -> &Popup {
        &self.popup
    }

    /// Render styled list items and optionally place the cursor on a 1-based row.
    pub fn set_items(
        &self,
        lua: &Lua,
        lines: Vec<StyledLine>,
        cursor_row: Option<usize>,
    ) -> LuaResult<()> {
        let mut view = PaneView::from_lines(lines);
        if let Some(row) = cursor_row {
            view = view.with_cursor_row(row);
        }
        self.popup.set_view(lua, &view)
    }

    /// Return the currently selected 1-based row.
    pub fn selected_row(&self, lua: &Lua) -> LuaResult<usize> {
        let row = nvim::api(lua)?.win_get_cursor(self.popup.win)?.row;
        Ok(usize::try_from(row).unwrap_or(1).max(1))
    }

    /// Wrap-move the menu cursor by `delta` within `1..=item_count` and return the new row.
    pub fn move_cursor(&self, lua: &Lua, delta: isize, item_count: usize) -> LuaResult<usize> {
        if item_count == 0 {
            return Ok(1);
        }
        let current = self.selected_row(lua)?.clamp(1, item_count);
        let step = delta.unsigned_abs() % item_count;
        let next = if delta >= 0 {
            if current + step > item_count {
                current + step - item_count
            } else {
                current + step
            }
        } else if current <= step {
            current + item_count - step
        } else {
            current - step
        };
        let api = nvim::api(lua)?;
        if api.win_is_valid(self.popup.win)? {
            // safe: `next` is guaranteed in `1..=item_count`, which fits well within i64.
            api.win_set_cursor(lua, self.popup.win, next as i64, 0)?;
        }
        Ok(next)
    }

    /// Bind a buffer-local keymap on this menu.
    pub fn bind_keymap(
        &self,
        lua: &Lua,
        mode: &str,
        lhs: &str,
        callback: LuaFunction,
    ) -> LuaResult<()> {
        self.popup.bind_keymap(lua, mode, lhs, callback)
    }

    /// Reposition and resize the menu popup.
    pub fn set_rect(&self, lua: &Lua, rect: WinRect) -> LuaResult<()> {
        self.popup.set_rect(lua, rect)
    }

    /// Move editor focus to the menu window.
    pub fn focus(&self, lua: &Lua) -> LuaResult<()> {
        self.popup.focus(lua)
    }

    /// Close the menu popup.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        self.popup.close(lua)
    }

    /// Open a centered single-select modal dialog with radio markers (`(●)` / `( )`).
    /// Invokes `on_select(choice: string)` when confirmed with `<CR>`.
    pub fn select(
        lua: &Lua,
        options: Vec<String>,
        current: Option<&str>,
        opts: MenuOpts,
        on_select: LuaFunction,
    ) -> LuaResult<Self> {
        let vp = viewport_rect(lua)?;
        let title_len = opts.title.as_deref().map_or(10, |t| t.chars().count());
        let max_opt_w = options
            .iter()
            .map(|o| o.chars().count() + 10)
            .max()
            .unwrap_or(20);
        let content_w = max_opt_w
            .max(SELECT_FOOTER.chars().count() + 2)
            .max(title_len + 6);
        let max_w = usize::try_from((vp.width - 4).max(30)).unwrap_or(60);
        // safe: clamped to `30..=max_w` where `max_w <= vp.width`.
        let width = content_w.clamp(30, max_w) as i64;
        let max_h = usize::try_from((vp.height - 4).max(5)).unwrap_or(18);
        // safe: clamped to `4..=max_h` where `max_h <= vp.height`.
        let height = (options.len().max(1) + 2).clamp(4, max_h) as i64;
        let rect = WinRect {
            row: ((vp.height - height) / 2).max(0),
            col: ((vp.width - width) / 2).max(0),
            width,
            height,
        };

        let menu = Self::open(lua, rect, opts)?;
        let initial_idx = current
            .and_then(|cur| options.iter().position(|o| o == cur))
            .unwrap_or(0);
        let cursor = Rc::new(Cell::new(initial_idx));
        let closed = Rc::new(Cell::new(false));
        let prev_guicursor = hide_cursor(lua)?;
        let augroup = nvim::api(lua)?.create_augroup(
            lua,
            &format!("NvimCoreMenuSelect_{}", menu.popup.buf),
            true,
        )?;

        let render = |lua: &Lua,
                      menu: &Menu,
                      options: &[String],
                      current: Option<&str>,
                      active: usize|
         -> LuaResult<()> {
            let mut lines = Vec::with_capacity(options.len() + 2);
            for (idx, opt) in options.iter().enumerate() {
                let is_saved = current == Some(opt.as_str());
                let is_active = idx == active;
                let radio = if is_saved { "(●)" } else { "( )" };
                let radio_hl = if is_saved { "DiagnosticOk" } else { "Comment" };
                let label_hl = if is_active { "Title" } else { "Normal" };
                lines.push(
                    StyledLine::plain("  ")
                        .push_styled(radio, radio_hl)
                        .push_styled(format!(" {opt}"), label_hl),
                );
            }
            if options.is_empty() {
                lines.push(StyledLine::styled("  (no options)", "Comment"));
            }
            lines.push(StyledLine::empty());
            lines.push(StyledLine::styled(SELECT_FOOTER, "Comment"));
            let row = if options.is_empty() { 1 } else { active + 1 };
            menu.set_items(lua, lines, Some(row))
        };

        render(lua, &menu, &options, current, cursor.get())?;

        let close_only = {
            let menu = menu.clone();
            let closed = Rc::clone(&closed);
            lua.create_function(move |lua, ()| {
                if closed.replace(true) {
                    return Ok(());
                }
                restore_cursor(lua, &prev_guicursor);
                if let Ok(api) = nvim::api(lua) {
                    let _ = api.del_augroup_by_id(augroup);
                }
                menu.close(lua)
            })?
        };

        let saved_owned = current.map(str::to_string);
        let bind_move = |lhs: &str, delta: isize| -> LuaResult<()> {
            let menu_c = menu.clone();
            let options_c = options.clone();
            let saved_c = saved_owned.clone();
            let cursor_c = Rc::clone(&cursor);
            menu.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    let len = options_c.len();
                    if len == 0 {
                        return Ok(());
                    }
                    let cur = cursor_c.get().min(len - 1);
                    let next = if delta < 0 {
                        cur.saturating_sub(1)
                    } else {
                        (cur + 1).min(len - 1)
                    };
                    cursor_c.set(next);
                    render(lua, &menu_c, &options_c, saved_c.as_deref(), next)
                })?,
            )
        };
        bind_move("j", 1)?;
        bind_move("<Down>", 1)?;
        bind_move("k", -1)?;
        bind_move("<Up>", -1)?;

        {
            let close_fn = close_only.clone();
            let options_c = options.clone();
            let cursor_c = Rc::clone(&cursor);
            menu.bind_keymap(
                lua,
                "n",
                "<CR>",
                lua.create_function(move |_, ()| {
                    let choice = options_c.get(cursor_c.get()).cloned();
                    close_fn.call::<()>(())?;
                    if let Some(c) = choice {
                        on_select.call::<()>(c)?;
                    }
                    Ok(())
                })?,
            )?;
        }

        for lhs in ["q", "<Esc>"] {
            menu.bind_keymap(lua, "n", lhs, close_only.clone())?;
        }

        let win_id = menu.popup.win;
        let win_closed_cb = lua.create_function(move |_, ev: LuaTable| {
            let matched: Option<String> = ev.get("match")?;
            if matched.and_then(|s| s.parse::<i64>().ok()) == Some(win_id) {
                close_only.call::<()>(())?;
            }
            Ok(())
        })?;
        let ev_opts = lua.create_table_with_capacity(0, 2)?;
        ev_opts.set("group", augroup)?;
        ev_opts.set("callback", win_closed_cb)?;
        nvim::api(lua)?.create_autocmd("WinClosed", &ev_opts)?;

        Ok(menu)
    }
}
