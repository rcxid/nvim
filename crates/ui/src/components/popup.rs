//! Reusable floating window container (`Popup`) positioned by [`WinRect`].

use mlua::prelude::*;
use nvim_sdk::nvim;

use crate::{
    layout::WinRect,
    renderer::{PaneView, apply_pane_view},
};

const DEFAULT_WINHIGHLIGHT: &str = "NormalFloat:Normal,FloatBorder:Normal,FloatTitle:Title";

/// Configuration options for opening a [`Popup`].
#[derive(Debug, Clone)]
pub struct PopupOpts {
    pub title: Option<String>,
    pub border: &'static str,
    pub focus: bool,
    pub modifiable: bool,
    pub cursorline: bool,
    pub wrap: bool,
    pub winhighlight: &'static str,
    pub namespace: &'static str,
    pub buftype: &'static str,
}

impl Default for PopupOpts {
    fn default() -> Self {
        Self {
            title: None,
            border: "rounded",
            focus: true,
            modifiable: false,
            cursorline: false,
            wrap: false,
            winhighlight: DEFAULT_WINHIGHLIGHT,
            namespace: "nvim_core_popup",
            buftype: "nofile",
        }
    }
}

impl PopupOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn focus(mut self, focus: bool) -> Self {
        self.focus = focus;
        self
    }

    pub fn cursorline(mut self, cursorline: bool) -> Self {
        self.cursorline = cursorline;
        self
    }

    pub fn modifiable(mut self, modifiable: bool) -> Self {
        self.modifiable = modifiable;
        self
    }

    pub fn buftype(mut self, buftype: &'static str) -> Self {
        self.buftype = buftype;
        self
    }
}

/// Handle to a single Neovim floating window and its scratch buffer.
#[derive(Debug, Clone)]
pub struct Popup {
    pub buf: i64,
    pub win: i64,
    pub ns: i64,
    title: Option<String>,
    border: &'static str,
}

/// Read the usable editor viewport (`columns`, `lines - cmdheight - 1`) as a [`WinRect`].
pub fn viewport_rect(lua: &Lua) -> LuaResult<WinRect> {
    let api = nvim::api(lua)?;
    let width = api.get_global_int(lua, "columns")?.max(1);
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    let height = (lines - cmdheight - 1).max(6);
    Ok(WinRect {
        row: 0,
        col: 0,
        width,
        height,
    })
}

/// Temporarily hide the editor cursor (for modal dialogs) and return the previous `guicursor`.
pub fn hide_cursor(lua: &Lua) -> LuaResult<Option<String>> {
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

/// Restore a previously saved `guicursor` value captured by [`hide_cursor`].
pub fn restore_cursor(lua: &Lua, prev: &Option<String>) {
    if let Some(gc) = prev {
        if let Ok(api) = nvim::api(lua) {
            let _ = api.set_global_option(lua, "guicursor", gc.as_str());
        }
    }
}

fn rect_config(lua: &Lua, rect: WinRect, title: Option<&str>, border: &str) -> LuaResult<LuaTable> {
    let cfg = lua.create_table_with_capacity(0, 9)?;
    cfg.set("relative", "editor")?;
    cfg.set("row", rect.row.max(0))?;
    cfg.set("col", rect.col.max(0))?;
    cfg.set("width", rect.width.max(1))?;
    cfg.set("height", rect.height.max(1))?;
    cfg.set("style", "minimal")?;
    cfg.set("border", border)?;
    if let Some(t) = title {
        cfg.set("title", format!(" {t} "))?;
        cfg.set("title_pos", "left")?;
    }
    Ok(cfg)
}

impl Popup {
    /// Open a floating window attached to an existing buffer at `rect`.
    pub fn attach_buf(lua: &Lua, buf: i64, rect: WinRect, opts: PopupOpts) -> LuaResult<Self> {
        let cfg = rect_config(lua, rect, opts.title.as_deref(), opts.border)?;
        let api = nvim::api(lua)?;
        let win = api.open_win(buf, opts.focus, &cfg)?;
        api.set_win_option(lua, win, "cursorline", opts.cursorline)?;
        api.set_win_option(lua, win, "wrap", opts.wrap)?;
        api.set_win_option(lua, win, "number", false)?;
        api.set_win_option(lua, win, "relativenumber", false)?;
        api.set_win_option(lua, win, "signcolumn", "no")?;
        api.set_win_option(lua, win, "winhighlight", opts.winhighlight)?;
        let ns = api.create_namespace(opts.namespace)?;

        Ok(Self {
            buf,
            win,
            ns,
            title: opts.title,
            border: opts.border,
        })
    }

    /// Create a scratch buffer and open a floating window at `rect`.
    pub fn open(lua: &Lua, rect: WinRect, opts: PopupOpts) -> LuaResult<Self> {
        let api = nvim::api(lua)?;
        let buf = api.create_buf(false, true)?;
        api.set_buf_option(lua, buf, "buftype", opts.buftype)?;
        api.set_buf_option(lua, buf, "bufhidden", "wipe")?;
        api.set_buf_option(lua, buf, "swapfile", false)?;
        api.set_buf_option(lua, buf, "modifiable", opts.modifiable)?;
        drop(api);
        Self::attach_buf(lua, buf, rect, opts)
    }

    /// Return `true` if the backing Neovim window is still open and valid.
    pub fn is_valid(&self, lua: &Lua) -> LuaResult<bool> {
        nvim::api(lua)?.win_is_valid(self.win)
    }

    /// Switch the buffer displayed in this floating window if it is still valid.
    pub fn set_buf(&mut self, lua: &Lua, buf: i64) -> LuaResult<()> {
        let api = nvim::api(lua)?;
        if !api.win_is_valid(self.win)? {
            return Ok(());
        }
        api.win_set_buf(self.win, buf)?;
        self.buf = buf;
        Ok(())
    }

    /// Reposition and resize this floating window to `rect`.
    pub fn set_rect(&self, lua: &Lua, rect: WinRect) -> LuaResult<()> {
        let api = nvim::api(lua)?;
        if !api.win_is_valid(self.win)? {
            return Ok(());
        }
        let cfg = rect_config(lua, rect, self.title.as_deref(), self.border)?;
        api.win_set_config(self.win, &cfg)
    }

    /// Reposition, resize, and update the title of this floating window.
    pub fn set_rect_with_title(
        &mut self,
        lua: &Lua,
        rect: WinRect,
        title: Option<String>,
    ) -> LuaResult<()> {
        let api = nvim::api(lua)?;
        if !api.win_is_valid(self.win)? {
            return Ok(());
        }
        self.title = title;
        let cfg = rect_config(lua, rect, self.title.as_deref(), self.border)?;
        api.win_set_config(self.win, &cfg)
    }

    /// Move editor focus to this floating window if it is still valid.
    pub fn focus(&self, lua: &Lua) -> LuaResult<()> {
        let api = nvim::api(lua)?;
        if api.win_is_valid(self.win)? {
            api.set_current_win(self.win)?;
        }
        Ok(())
    }

    /// Render a declarative [`PaneView`] into this popup's buffer.
    pub fn set_view(&self, lua: &Lua, view: &PaneView) -> LuaResult<()> {
        apply_pane_view(lua, self.buf, Some(self.win), self.ns, view)
    }

    /// Bind a buffer-local keymap (`nowait`, `silent`) on this popup's buffer.
    pub fn bind_keymap(
        &self,
        lua: &Lua,
        mode: &str,
        lhs: &str,
        callback: LuaFunction,
    ) -> LuaResult<()> {
        let opts = lua.create_table_with_capacity(0, 3)?;
        opts.set("buffer", self.buf)?;
        opts.set("nowait", true)?;
        opts.set("silent", true)?;
        nvim::api(lua)?.keymap_set(mode, lhs, callback, &opts)
    }

    /// Close this floating window if it is still valid.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        let api = nvim::api(lua)?;
        if api.win_is_valid(self.win).unwrap_or(false) {
            let _ = api.win_close(self.win, true);
        }
        Ok(())
    }
}
