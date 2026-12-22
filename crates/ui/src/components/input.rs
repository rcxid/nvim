//! Single-line editable prompt input component built on [`Popup`].

use mlua::prelude::*;
use nvim_sdk::nvim;

use crate::{
    components::popup::{Popup, PopupOpts},
    layout::WinRect,
};

/// Configuration options for opening an [`Input`].
#[derive(Debug, Clone)]
pub struct InputOpts {
    pub title: Option<String>,
    pub prompt: String,
    pub default: String,
    pub namespace: &'static str,
    pub start_insert: bool,
}

impl Default for InputOpts {
    fn default() -> Self {
        Self {
            title: None,
            prompt: "> ".to_string(),
            default: String::new(),
            namespace: "nvim_core_input",
            start_insert: true,
        }
    }
}

impl InputOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = prompt.into();
        self
    }

    pub fn with_default(mut self, default: impl Into<String>) -> Self {
        self.default = default.into();
        self
    }

    pub fn start_insert(mut self, start_insert: bool) -> Self {
        self.start_insert = start_insert;
        self
    }
}

/// Single-line floating prompt input backed by a `buftype=prompt` [`Popup`].
#[derive(Debug, Clone)]
pub struct Input {
    popup: Popup,
    prompt: String,
}

impl Input {
    /// Open an input floating window at `rect`.
    pub fn open(lua: &Lua, rect: WinRect, opts: InputOpts) -> LuaResult<Self> {
        let mut popup_opts = PopupOpts::default()
            .focus(true)
            .modifiable(true)
            .buftype("prompt");
        popup_opts.namespace = opts.namespace;
        if let Some(title) = opts.title {
            popup_opts = popup_opts.with_title(title);
        }

        let popup = Popup::open(lua, rect, popup_opts)?;
        let vim: LuaTable = lua.globals().get("vim")?;
        let fn_tbl: LuaTable = vim.get("fn")?;
        let prompt_setprompt: LuaFunction = fn_tbl.get("prompt_setprompt")?;
        prompt_setprompt.call::<()>((popup.buf, opts.prompt.as_str()))?;

        let api = nvim::api(lua)?;
        if !opts.default.is_empty() {
            api.buf_set_lines(
                popup.buf,
                0,
                -1,
                false,
                vec![format!("{}{}", opts.prompt, opts.default)],
            )?;
        }
        if opts.start_insert {
            let _ = api.cmd("startinsert!");
        }

        Ok(Self {
            popup,
            prompt: opts.prompt,
        })
    }

    /// Return the underlying [`Popup`] handle.
    pub fn popup(&self) -> &Popup {
        &self.popup
    }

    /// Read the current user-entered text with the prompt prefix stripped.
    pub fn text(&self, lua: &Lua) -> LuaResult<String> {
        let lines = nvim::api(lua)?.buf_get_lines(self.popup.buf, 0, 1, false)?;
        let raw = lines.into_iter().next().unwrap_or_default();
        Ok(raw.strip_prefix(&self.prompt).unwrap_or(&raw).to_string())
    }

    /// Register a callback invoked on `TextChanged` and `TextChangedI` with the current text.
    pub fn on_change(&self, lua: &Lua, augroup: i64, callback: LuaFunction) -> LuaResult<()> {
        let buf = self.popup.buf;
        let prompt = self.prompt.clone();
        let autocmd_opts = lua.create_table_with_capacity(0, 3)?;
        autocmd_opts.set("group", augroup)?;
        autocmd_opts.set("buffer", buf)?;
        autocmd_opts.set(
            "callback",
            lua.create_function(move |lua, ()| {
                let lines = nvim::api(lua)?.buf_get_lines(buf, 0, 1, false)?;
                let raw = lines.into_iter().next().unwrap_or_default();
                let value = raw.strip_prefix(&prompt).unwrap_or(&raw).to_string();
                callback.call::<()>(value)
            })?,
        )?;
        let api = nvim::api(lua)?;
        api.create_autocmd("TextChanged", &autocmd_opts)?;
        api.create_autocmd("TextChangedI", &autocmd_opts)?;
        Ok(())
    }

    /// Bind `<CR>` in normal and insert modes to invoke `callback` with the current text.
    pub fn on_submit(&self, lua: &Lua, callback: LuaFunction) -> LuaResult<()> {
        let buf = self.popup.buf;
        let prompt = self.prompt.clone();
        let handler = lua.create_function(move |lua, ()| {
            let lines = nvim::api(lua)?.buf_get_lines(buf, 0, 1, false)?;
            let raw = lines.into_iter().next().unwrap_or_default();
            let value = raw.strip_prefix(&prompt).unwrap_or(&raw).to_string();
            callback.call::<()>(value)
        })?;
        self.popup.bind_keymap(lua, "i", "<CR>", handler.clone())?;
        self.popup.bind_keymap(lua, "n", "<CR>", handler)
    }

    /// Bind `<Esc>` (normal/insert) and `q` (normal) to invoke `callback`.
    pub fn on_cancel(&self, lua: &Lua, callback: LuaFunction) -> LuaResult<()> {
        self.popup
            .bind_keymap(lua, "i", "<Esc>", callback.clone())?;
        self.popup
            .bind_keymap(lua, "n", "<Esc>", callback.clone())?;
        self.popup.bind_keymap(lua, "n", "q", callback)
    }

    /// Reposition and resize the input popup.
    pub fn set_rect(&self, lua: &Lua, rect: WinRect) -> LuaResult<()> {
        self.popup.set_rect(lua, rect)
    }

    /// Move editor focus to the input window.
    pub fn focus(&self, lua: &Lua) -> LuaResult<()> {
        self.popup.focus(lua)
    }

    /// Close the input popup.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        self.popup.close(lua)
    }
}
