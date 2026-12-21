//! Lightweight cached wrapper over Neovim's stable `vim.api` Lua table.
//!
//! Avoids C-ABI coupling (unlike `nvim-oxi`) while caching `LuaFunction` handles
//! in `mlua`'s `AppData` so repeated calls skip global `_G.vim.api` lookups.

use mlua::prelude::*;

pub struct NvimApi {
    create_buf: LuaFunction,
    buf_is_valid: LuaFunction,
    buf_set_lines: LuaFunction,
    buf_clear_namespace: LuaFunction,
    buf_set_extmark: LuaFunction,
    create_namespace: LuaFunction,
    open_win: LuaFunction,
    win_is_valid: LuaFunction,
    win_close: LuaFunction,
    win_set_config: LuaFunction,
    get_option_value: LuaFunction,
    set_option_value: LuaFunction,
    create_augroup: LuaFunction,
    del_augroup_by_id: LuaFunction,
    create_autocmd: LuaFunction,
}

impl NvimApi {
    pub fn from_lua(lua: &Lua) -> LuaResult<Self> {
        let vim: LuaTable = lua.globals().get("vim")?;
        let api: LuaTable = vim.get("api")?;
        Ok(Self {
            create_buf: api.get("nvim_create_buf")?,
            buf_is_valid: api.get("nvim_buf_is_valid")?,
            buf_set_lines: api.get("nvim_buf_set_lines")?,
            buf_clear_namespace: api.get("nvim_buf_clear_namespace")?,
            buf_set_extmark: api.get("nvim_buf_set_extmark")?,
            create_namespace: api.get("nvim_create_namespace")?,
            open_win: api.get("nvim_open_win")?,
            win_is_valid: api.get("nvim_win_is_valid")?,
            win_close: api.get("nvim_win_close")?,
            win_set_config: api.get("nvim_win_set_config")?,
            get_option_value: api.get("nvim_get_option_value")?,
            set_option_value: api.get("nvim_set_option_value")?,
            create_augroup: api.get("nvim_create_augroup")?,
            del_augroup_by_id: api.get("nvim_del_augroup_by_id")?,
            create_autocmd: api.get("nvim_create_autocmd")?,
        })
    }

    pub fn create_buf(&self, listed: bool, scratch: bool) -> LuaResult<i64> {
        self.create_buf.call((listed, scratch))
    }

    pub fn buf_is_valid(&self, buf: i64) -> LuaResult<bool> {
        self.buf_is_valid.call(buf)
    }

    pub fn buf_set_lines(
        &self,
        buf: i64,
        start: i64,
        end: i64,
        strict_indexing: bool,
        lines: Vec<String>,
    ) -> LuaResult<()> {
        self.buf_set_lines
            .call((buf, start, end, strict_indexing, lines))
    }

    pub fn buf_clear_namespace(
        &self,
        buf: i64,
        ns: i64,
        line_start: i64,
        line_end: i64,
    ) -> LuaResult<()> {
        self.buf_clear_namespace
            .call((buf, ns, line_start, line_end))
    }

    pub fn buf_set_extmark(
        &self,
        lua: &Lua,
        buf: i64,
        ns: i64,
        line: i64,
        col_start: i64,
        col_end: i64,
        hl_group: &str,
    ) -> LuaResult<i64> {
        let opts = lua.create_table_with_capacity(0, 2)?;
        opts.set("end_col", col_end)?;
        opts.set("hl_group", hl_group)?;
        self.buf_set_extmark.call((buf, ns, line, col_start, opts))
    }

    pub fn create_namespace(&self, name: &str) -> LuaResult<i64> {
        self.create_namespace.call(name)
    }

    pub fn open_win(&self, buf: i64, enter: bool, cfg: &LuaTable) -> LuaResult<i64> {
        self.open_win.call((buf, enter, cfg))
    }

    pub fn win_is_valid(&self, win: i64) -> LuaResult<bool> {
        self.win_is_valid.call(win)
    }

    pub fn win_close(&self, win: i64, force: bool) -> LuaResult<()> {
        self.win_close.call((win, force))
    }

    pub fn win_set_config(&self, win: i64, cfg: &LuaTable) -> LuaResult<()> {
        self.win_set_config.call((win, cfg))
    }

    pub fn get_global_int(&self, lua: &Lua, name: &str) -> LuaResult<i64> {
        let opts = lua.create_table()?;
        self.get_option_value.call((name, opts))
    }

    pub fn set_buf_option<V: IntoLua>(
        &self,
        lua: &Lua,
        buf: i64,
        name: &str,
        value: V,
    ) -> LuaResult<()> {
        let opts = lua.create_table_with_capacity(0, 1)?;
        opts.set("buf", buf)?;
        self.set_option_value.call((name, value, opts))
    }

    pub fn set_win_option<V: IntoLua>(
        &self,
        lua: &Lua,
        win: i64,
        name: &str,
        value: V,
    ) -> LuaResult<()> {
        let opts = lua.create_table_with_capacity(0, 1)?;
        opts.set("win", win)?;
        self.set_option_value.call((name, value, opts))
    }

    pub fn create_augroup(&self, lua: &Lua, name: &str, clear: bool) -> LuaResult<i64> {
        let opts = lua.create_table_with_capacity(0, 1)?;
        opts.set("clear", clear)?;
        self.create_augroup.call((name, opts))
    }

    pub fn del_augroup_by_id(&self, id: i64) -> LuaResult<()> {
        self.del_augroup_by_id.call(id)
    }

    pub fn create_autocmd(&self, event: &str, opts: &LuaTable) -> LuaResult<i64> {
        self.create_autocmd.call((event, opts))
    }
}

/// Ensure `NvimApi` is initialized once in `lua`'s `AppData` and return a reference to it.
pub fn api(lua: &Lua) -> LuaResult<mlua::AppDataRef<'_, NvimApi>> {
    if lua.app_data_ref::<NvimApi>().is_none() {
        let instance = NvimApi::from_lua(lua)?;
        lua.set_app_data(instance);
    }
    Ok(lua
        .app_data_ref::<NvimApi>()
        .expect("NvimApi was just inserted into AppData"))
}
