//! Read-only preview pane component (`Preview`) built on [`Popup`] and [`PaneView`].

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::popup::{Popup, PopupOpts},
    layout::WinRect,
    renderer::PaneView,
};

/// Configuration options for opening a [`Preview`].
#[derive(Debug, Clone)]
pub struct PreviewOpts {
    pub title: Option<String>,
    pub wrap: bool,
    pub namespace: &'static str,
}

impl Default for PreviewOpts {
    fn default() -> Self {
        Self {
            title: None,
            wrap: false,
            namespace: "nvim_core_preview",
        }
    }
}

impl PreviewOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }
}

/// Read-only floating preview pane with filetype highlighting and line centering.
#[derive(Debug, Clone)]
pub struct Preview {
    popup: Popup,
}

impl Preview {
    /// Open an unfocused read-only preview floating window at `rect`.
    pub fn open(lua: &Lua, rect: WinRect, opts: PreviewOpts) -> LuaResult<Self> {
        let mut popup_opts = PopupOpts::default().focus(false);
        popup_opts.wrap = opts.wrap;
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

    /// Render a full [`PaneView`] into the preview pane.
    pub fn set_view(&self, lua: &Lua, view: &PaneView) -> LuaResult<()> {
        self.popup.set_view(lua, view)
    }

    /// Render plain text lines with an optional Neovim `filetype`.
    pub fn set_text(
        &self,
        lua: &Lua,
        lines: Vec<String>,
        filetype: Option<String>,
    ) -> LuaResult<()> {
        let styled = lines.into_iter().map(StyledLine::plain).collect();
        let mut view = PaneView::from_lines(styled);
        if let Some(ft) = filetype {
            view = view.with_filetype(ft);
        }
        self.popup.set_view(lua, &view)
    }

    /// Show a single styled status message (e.g. empty/binary/error notice) and clear filetype.
    pub fn set_message(&self, lua: &Lua, message: &str, group: &'static str) -> LuaResult<()> {
        let view = PaneView::from_lines(vec![StyledLine::styled(message, group)]).with_filetype("");
        self.popup.set_view(lua, &view)
    }

    /// Move the preview cursor to 1-based `line` and center it via `normal! zz`.
    pub fn scroll_to_center(&self, lua: &Lua, line: usize) -> LuaResult<()> {
        let api = nvim::api(lua)?;
        if !api.win_is_valid(self.popup.win)? {
            return Ok(());
        }
        let row = i64::try_from(line.max(1)).unwrap_or(1);
        let _ = api.win_set_cursor(lua, self.popup.win, row, 0);
        let vim: LuaTable = lua.globals().get("vim")?;
        let api_tbl: LuaTable = vim.get("api")?;
        let win_call: LuaFunction = api_tbl.get("nvim_win_call")?;
        let _ = win_call.call::<()>((
            self.popup.win,
            lua.create_function(|lua, ()| {
                let _ = nvim::api(lua)?.cmd("normal! zz");
                Ok(())
            })?,
        ));
        Ok(())
    }

    /// Reposition and resize the preview popup.
    pub fn set_rect(&self, lua: &Lua, rect: WinRect) -> LuaResult<()> {
        self.popup.set_rect(lua, rect)
    }

    /// Close the preview popup.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        self.popup.close(lua)
    }
}
