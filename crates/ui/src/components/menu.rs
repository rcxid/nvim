//! Selectable list component (`Menu`) built on [`Popup`] and [`PaneView`].

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::popup::{Popup, PopupOpts},
    layout::WinRect,
    renderer::PaneView,
};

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
}
