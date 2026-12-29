//! Lightweight cached wrapper over Neovim's stable `vim.api` / `vim.fn` / `vim.keymap` tables.
//!
//! Avoids C-ABI coupling (unlike `nvim-oxi`) while caching `LuaFunction` handles
//! in `mlua`'s `AppData` so repeated calls skip global `_G.vim` lookups.

use std::rc::Rc;

use anyhow::Context;
use mlua::prelude::*;

/// Screen coordinates returned by `vim.fn.getmousepos()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MousePos {
    pub screenrow: i64,
    pub screencol: i64,
}

/// LSP diagnostic error and warning counts for a buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiagCounts {
    pub errors: i64,
    pub warnings: i64,
}

/// 1-based line (`row`) and 0-based byte column (`col`) position returned by Neovim APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorPos {
    pub row: i64,
    pub col: i64,
}

/// Convert an `anyhow::Error` into a `LuaError` while preserving the full context chain.
pub fn to_lua_err(err: anyhow::Error) -> LuaError {
    LuaError::runtime(format!("{err:#}"))
}

/// Ensure `T` is initialized in `lua`'s `AppData` and return an immutable reference without panicking.
pub fn state_ref<T: Default + 'static>(lua: &Lua) -> LuaResult<mlua::AppDataRef<'_, T>> {
    if lua.app_data_ref::<T>().is_none() {
        lua.set_app_data(T::default());
    }
    lua.app_data_ref::<T>()
        .context("failed to borrow AppData state")
        .map_err(to_lua_err)
}

/// Ensure `T` is initialized in `lua`'s `AppData` and return a mutable reference without panicking.
pub fn state_mut<T: Default + 'static>(lua: &Lua) -> LuaResult<mlua::AppDataRefMut<'_, T>> {
    if lua.app_data_ref::<T>().is_none() {
        lua.set_app_data(T::default());
    }
    lua.app_data_mut::<T>()
        .context("failed to mutably borrow AppData state")
        .map_err(to_lua_err)
}

pub struct NvimApi {
    create_buf: LuaFunction,
    buf_is_valid: LuaFunction,
    buf_set_lines: LuaFunction,
    buf_get_lines: LuaFunction,
    buf_line_count: LuaFunction,
    buf_get_mark: LuaFunction,
    buf_get_name: LuaFunction,
    buf_clear_namespace: LuaFunction,
    buf_set_extmark: LuaFunction,
    create_namespace: LuaFunction,
    open_win: LuaFunction,
    win_is_valid: LuaFunction,
    win_close: LuaFunction,
    win_set_config: LuaFunction,
    win_get_config: LuaFunction,
    win_set_buf: LuaFunction,
    win_get_buf: LuaFunction,
    win_get_width: LuaFunction,
    win_set_width: LuaFunction,
    win_get_cursor: LuaFunction,
    win_set_cursor: LuaFunction,
    get_current_win: LuaFunction,
    set_current_win: LuaFunction,
    get_current_buf: LuaFunction,
    set_current_buf: LuaFunction,
    buf_delete: LuaFunction,
    list_wins: LuaFunction,
    list_bufs: LuaFunction,
    list_uis: LuaFunction,
    get_option_value: LuaFunction,
    set_option_value: LuaFunction,
    create_augroup: LuaFunction,
    del_augroup_by_id: LuaFunction,
    create_autocmd: LuaFunction,
    create_user_command: LuaFunction,
    cmd: LuaTable,
    keymap_set: LuaFunction,
    keymap_del: LuaFunction,
    get_keymap: LuaFunction,
    buf_get_keymap: LuaFunction,
    vim_g: LuaTable,
    fn_getcwd: LuaFunction,
    fn_fnamemodify: LuaFunction,
    fn_fnameescape: LuaFunction,
    fn_argc: LuaFunction,
    filetype_match: LuaFunction,
    fn_stdpath: LuaFunction,
    fn_mode: LuaFunction,
    fn_line: LuaFunction,
    fn_setreg: LuaFunction,
    set_hl: LuaFunction,
    get_hl: LuaFunction,
    win_call: LuaFunction,
    tabpage_list_wins: LuaFunction,
    get_mode: LuaFunction,
    replace_termcodes: LuaFunction,
    feedkeys: LuaFunction,
    schedule: LuaFunction,
    defer_fn: LuaFunction,
    fn_termopen: LuaFunction,
    fn_prompt_setprompt: LuaFunction,
    fn_getcharstr: LuaFunction,
    fn_keytrans: LuaFunction,
    fn_getmousepos: LuaFunction,
    fn_strdisplaywidth: LuaFunction,
    fn_strcharpart: LuaFunction,
    fn_complete: LuaFunction,
    diagnostic_count: LuaFunction,
    diagnostic_err_key: i64,
    diagnostic_warn_key: i64,
    package_loaded: LuaTable,
    notify: LuaFunction,
    ui_input: LuaFunction,
    ui_select: LuaFunction,
    vim_v: LuaTable,
    ts_start: LuaFunction,
    ts_stop: LuaFunction,
    ts_get_node: LuaFunction,
    ts_lang_get_lang: LuaFunction,
    ts_lang_inspect: LuaFunction,
    ts_highlighter_active: LuaTable,
    opt_rtp: LuaTable,
    lsp_get_clients: LuaFunction,
    lsp_make_position_params: LuaFunction,
    lsp_uri_to_fname: LuaFunction,
    lsp_uri_from_fname: LuaFunction,
}

impl NvimApi {
    pub fn from_lua(lua: &Lua) -> LuaResult<Self> {
        let vim: LuaTable = lua.globals().get("vim")?;
        let api: LuaTable = vim.get("api")?;
        let vfn: LuaTable = vim.get("fn")?;
        let keymap: LuaTable = vim.get("keymap")?;
        let filetype: LuaTable = vim.get("filetype")?;
        let ui: LuaTable = vim.get("ui")?;
        let diagnostic: LuaTable = vim.get("diagnostic")?;
        let severity: LuaTable = diagnostic.get("severity")?;
        let treesitter: LuaTable = vim.get("treesitter")?;
        let ts_lang: LuaTable = treesitter.get("language")?;
        let ts_highlighter: LuaTable = treesitter.get("highlighter")?;
        let opt: LuaTable = vim.get("opt")?;
        let package: LuaTable = lua.globals().get("package")?;
        let lsp: LuaTable = vim.get("lsp")?;
        let lsp_util: LuaTable = lsp.get("util")?;
        Ok(Self {
            create_buf: api.get("nvim_create_buf")?,
            buf_is_valid: api.get("nvim_buf_is_valid")?,
            buf_set_lines: api.get("nvim_buf_set_lines")?,
            buf_get_lines: api.get("nvim_buf_get_lines")?,
            buf_line_count: api.get("nvim_buf_line_count")?,
            buf_get_mark: api.get("nvim_buf_get_mark")?,
            buf_get_name: api.get("nvim_buf_get_name")?,
            buf_clear_namespace: api.get("nvim_buf_clear_namespace")?,
            buf_set_extmark: api.get("nvim_buf_set_extmark")?,
            create_namespace: api.get("nvim_create_namespace")?,
            open_win: api.get("nvim_open_win")?,
            win_is_valid: api.get("nvim_win_is_valid")?,
            win_close: api.get("nvim_win_close")?,
            win_set_config: api.get("nvim_win_set_config")?,
            win_get_config: api.get("nvim_win_get_config")?,
            win_set_buf: api.get("nvim_win_set_buf")?,
            win_get_buf: api.get("nvim_win_get_buf")?,
            win_get_width: api.get("nvim_win_get_width")?,
            win_set_width: api.get("nvim_win_set_width")?,
            win_get_cursor: api.get("nvim_win_get_cursor")?,
            win_set_cursor: api.get("nvim_win_set_cursor")?,
            get_current_win: api.get("nvim_get_current_win")?,
            set_current_win: api.get("nvim_set_current_win")?,
            get_current_buf: api.get("nvim_get_current_buf")?,
            set_current_buf: api.get("nvim_set_current_buf")?,
            buf_delete: api.get("nvim_buf_delete")?,
            list_wins: api.get("nvim_list_wins")?,
            list_bufs: api.get("nvim_list_bufs")?,
            list_uis: api.get("nvim_list_uis")?,
            get_option_value: api.get("nvim_get_option_value")?,
            set_option_value: api.get("nvim_set_option_value")?,
            create_augroup: api.get("nvim_create_augroup")?,
            del_augroup_by_id: api.get("nvim_del_augroup_by_id")?,
            create_autocmd: api.get("nvim_create_autocmd")?,
            create_user_command: api.get("nvim_create_user_command")?,
            cmd: vim.get("cmd")?,
            keymap_set: keymap.get("set")?,
            keymap_del: keymap.get("del")?,
            get_keymap: api.get("nvim_get_keymap")?,
            buf_get_keymap: api.get("nvim_buf_get_keymap")?,
            vim_g: vim.get("g")?,
            fn_getcwd: vfn.get("getcwd")?,
            fn_fnamemodify: vfn.get("fnamemodify")?,
            fn_fnameescape: vfn.get("fnameescape")?,
            fn_argc: vfn.get("argc")?,
            filetype_match: filetype.get("match")?,
            fn_stdpath: vfn.get("stdpath")?,
            fn_mode: vfn.get("mode")?,
            fn_line: vfn.get("line")?,
            fn_setreg: vfn.get("setreg")?,
            set_hl: api.get("nvim_set_hl")?,
            get_hl: api.get("nvim_get_hl")?,
            win_call: api.get("nvim_win_call")?,
            tabpage_list_wins: api.get("nvim_tabpage_list_wins")?,
            get_mode: api.get("nvim_get_mode")?,
            replace_termcodes: api.get("nvim_replace_termcodes")?,
            feedkeys: api.get("nvim_feedkeys")?,
            schedule: vim.get("schedule")?,
            defer_fn: vim.get("defer_fn")?,
            fn_termopen: vfn.get("termopen")?,
            fn_prompt_setprompt: vfn.get("prompt_setprompt")?,
            fn_getcharstr: vfn.get("getcharstr")?,
            fn_keytrans: vfn.get("keytrans")?,
            fn_getmousepos: vfn.get("getmousepos")?,
            fn_strdisplaywidth: vfn.get("strdisplaywidth")?,
            fn_strcharpart: vfn.get("strcharpart")?,
            fn_complete: vfn.get("complete")?,
            diagnostic_count: diagnostic.get("count")?,
            diagnostic_err_key: severity.get("ERROR").unwrap_or(1),
            diagnostic_warn_key: severity.get("WARN").unwrap_or(2),
            package_loaded: package.get("loaded")?,
            notify: vim.get("notify")?,
            ui_input: ui.get("input")?,
            ui_select: ui.get("select")?,
            vim_v: vim.get("v")?,
            ts_start: treesitter.get("start")?,
            ts_stop: treesitter.get("stop")?,
            ts_get_node: treesitter.get("get_node")?,
            ts_lang_get_lang: ts_lang.get("get_lang")?,
            ts_lang_inspect: ts_lang.get("inspect")?,
            ts_highlighter_active: ts_highlighter.get("active")?,
            opt_rtp: opt.get("runtimepath")?,
            lsp_get_clients: lsp.get("get_clients")?,
            lsp_make_position_params: lsp_util.get("make_position_params")?,
            lsp_uri_to_fname: vim.get("uri_to_fname")?,
            lsp_uri_from_fname: vim.get("uri_from_fname")?,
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

    pub fn buf_get_lines(
        &self,
        buf: i64,
        start: i64,
        end: i64,
        strict_indexing: bool,
    ) -> LuaResult<Vec<String>> {
        self.buf_get_lines.call((buf, start, end, strict_indexing))
    }

    pub fn buf_line_count(&self, buf: i64) -> LuaResult<i64> {
        self.buf_line_count.call(buf)
    }

    pub fn buf_get_mark(&self, buf: i64, name: &str) -> LuaResult<CursorPos> {
        let pos: LuaTable = self.buf_get_mark.call((buf, name))?;
        Ok(CursorPos {
            row: pos.get(1)?,
            col: pos.get(2)?,
        })
    }

    pub fn buf_get_name(&self, buf: i64) -> LuaResult<String> {
        self.buf_get_name.call(buf)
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

    pub fn buf_set_extmark_eol(
        &self,
        lua: &Lua,
        buf: i64,
        ns: i64,
        line: i64,
        text: &str,
        hl_group: &str,
    ) -> LuaResult<i64> {
        let opts = lua.create_table_with_capacity(0, 2)?;
        let virt = lua.create_sequence_from([vec![text.to_string(), hl_group.to_string()]])?;
        opts.set("virt_text", virt)?;
        opts.set("virt_text_pos", "eol")?;
        self.buf_set_extmark.call((buf, ns, line, 0, opts))
    }

    pub fn buf_set_sign_extmark(
        &self,
        lua: &Lua,
        buf: i64,
        ns: i64,
        line: i64,
        sign_text: &str,
        sign_hl_group: &str,
        priority: i64,
    ) -> LuaResult<i64> {
        let opts = lua.create_table_with_capacity(0, 3)?;
        opts.set("sign_text", sign_text)?;
        opts.set("sign_hl_group", sign_hl_group)?;
        opts.set("priority", priority)?;
        self.buf_set_extmark.call((buf, ns, line, 0, opts))
    }

    pub fn buf_set_overlay_extmark(
        &self,
        lua: &Lua,
        buf: i64,
        ns: i64,
        line: i64,
        col: i64,
        use_win_col: bool,
        text: &str,
        hl_group: &str,
    ) -> LuaResult<i64> {
        let opts = lua.create_table_with_capacity(0, 4)?;
        let virt = lua.create_sequence_from([vec![text.to_string(), hl_group.to_string()]])?;
        opts.set("virt_text", virt)?;
        opts.set("virt_text_pos", "overlay")?;
        opts.set("priority", 1)?;
        if use_win_col {
            opts.set("virt_text_win_col", col)?;
            self.buf_set_extmark.call((buf, ns, line, 0, opts))
        } else {
            self.buf_set_extmark.call((buf, ns, line, col, opts))
        }
    }

    pub fn buf_set_inline_extmark(
        &self,
        lua: &Lua,
        buf: i64,
        ns: i64,
        line: i64,
        col: i64,
        text: &str,
        hl_group: &str,
    ) -> LuaResult<i64> {
        let opts = lua.create_table_with_capacity(0, 3)?;
        let virt = lua.create_sequence_from([vec![text.to_string(), hl_group.to_string()]])?;
        opts.set("virt_text", virt)?;
        opts.set("virt_text_pos", "inline")?;
        opts.set("priority", 200)?;
        self.buf_set_extmark.call((buf, ns, line, col, opts))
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

    pub fn win_get_config(&self, win: i64) -> LuaResult<LuaTable> {
        self.win_get_config.call(win)
    }

    pub fn win_set_buf(&self, win: i64, buf: i64) -> LuaResult<()> {
        self.win_set_buf.call((win, buf))
    }

    pub fn win_get_buf(&self, win: i64) -> LuaResult<i64> {
        self.win_get_buf.call(win)
    }

    pub fn win_get_width(&self, win: i64) -> LuaResult<i64> {
        self.win_get_width.call(win)
    }

    pub fn win_set_width(&self, win: i64, width: i64) -> LuaResult<()> {
        self.win_set_width.call((win, width))
    }

    pub fn win_get_cursor(&self, win: i64) -> LuaResult<CursorPos> {
        let pos: LuaTable = self.win_get_cursor.call(win)?;
        Ok(CursorPos {
            row: pos.get(1)?,
            col: pos.get(2)?,
        })
    }

    pub fn win_set_cursor(&self, lua: &Lua, win: i64, row: i64, col: i64) -> LuaResult<()> {
        let pos = lua.create_sequence_from([row, col])?;
        self.win_set_cursor.call((win, pos))
    }

    pub fn get_current_win(&self) -> LuaResult<i64> {
        self.get_current_win.call(())
    }

    pub fn set_current_win(&self, win: i64) -> LuaResult<()> {
        self.set_current_win.call(win)
    }

    pub fn get_current_buf(&self) -> LuaResult<i64> {
        self.get_current_buf.call(())
    }

    pub fn set_current_buf(&self, buf: i64) -> LuaResult<()> {
        self.set_current_buf.call(buf)
    }

    pub fn buf_delete(&self, buf: i64, opts: &LuaTable) -> LuaResult<()> {
        self.buf_delete.call((buf, opts))
    }

    pub fn getmousepos(&self) -> LuaResult<MousePos> {
        let tbl: LuaTable = self.fn_getmousepos.call(())?;
        Ok(MousePos {
            screenrow: tbl.get("screenrow").unwrap_or(0),
            screencol: tbl.get("screencol").unwrap_or(0),
        })
    }

    pub fn strdisplaywidth(&self, text: &str) -> LuaResult<i64> {
        self.fn_strdisplaywidth.call(text)
    }

    pub fn strcharpart(&self, text: &str, start: i64, count: i64) -> LuaResult<String> {
        self.fn_strcharpart.call((text, start, count))
    }

    pub fn list_wins(&self) -> LuaResult<Vec<i64>> {
        self.list_wins.call(())
    }

    pub fn list_bufs(&self) -> LuaResult<Vec<i64>> {
        self.list_bufs.call(())
    }

    pub fn has_ui(&self) -> LuaResult<bool> {
        let uis: LuaTable = self.list_uis.call(())?;
        Ok(uis.raw_len() > 0)
    }

    pub fn get_global_int(&self, lua: &Lua, name: &str) -> LuaResult<i64> {
        let opts = lua.create_table()?;
        self.get_option_value.call((name, opts))
    }

    pub fn get_global_str(&self, lua: &Lua, name: &str) -> LuaResult<String> {
        let opts = lua.create_table()?;
        self.get_option_value.call((name, opts))
    }

    pub fn set_global_option<V: IntoLua>(&self, lua: &Lua, name: &str, value: V) -> LuaResult<()> {
        let opts = lua.create_table()?;
        self.set_option_value.call((name, value, opts))
    }

    pub fn set_global_var<V: IntoLua>(&self, name: &str, value: V) -> LuaResult<()> {
        self.vim_g.set(name, value)
    }

    pub fn get_buf_option_bool(&self, lua: &Lua, buf: i64, name: &str) -> LuaResult<bool> {
        let opts = lua.create_table_with_capacity(0, 1)?;
        opts.set("buf", buf)?;
        self.get_option_value.call((name, opts))
    }

    pub fn get_buf_option_str(&self, lua: &Lua, buf: i64, name: &str) -> LuaResult<String> {
        let opts = lua.create_table_with_capacity(0, 1)?;
        opts.set("buf", buf)?;
        self.get_option_value.call((name, opts))
    }

    pub fn get_buf_option_int(&self, lua: &Lua, buf: i64, name: &str) -> LuaResult<i64> {
        let opts = lua.create_table_with_capacity(0, 1)?;
        opts.set("buf", buf)?;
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

    pub fn create_user_command(
        &self,
        name: &str,
        command: LuaFunction,
        opts: &LuaTable,
    ) -> LuaResult<()> {
        self.create_user_command.call((name, command, opts))
    }

    pub fn cmd(&self, command: &str) -> LuaResult<()> {
        self.cmd.call(command)
    }

    pub fn keymap_set(
        &self,
        mode: &str,
        lhs: &str,
        rhs: LuaFunction,
        opts: &LuaTable,
    ) -> LuaResult<()> {
        self.keymap_set.call((mode, lhs, rhs, opts))
    }

    pub fn keymap_del(&self, mode: &str, lhs: &str) -> LuaResult<()> {
        self.keymap_del.call((mode, lhs))
    }

    pub fn getcwd(&self) -> LuaResult<String> {
        self.fn_getcwd.call(())
    }

    pub fn fnamemodify(&self, path: &str, mods: &str) -> LuaResult<String> {
        self.fn_fnamemodify.call((path, mods))
    }

    pub fn fnameescape(&self, path: &str) -> LuaResult<String> {
        self.fn_fnameescape.call(path)
    }

    pub fn argc(&self) -> LuaResult<i64> {
        self.fn_argc.call(())
    }

    pub fn stdpath(&self, what: &str) -> LuaResult<String> {
        self.fn_stdpath.call(what)
    }

    pub fn mode(&self) -> LuaResult<String> {
        self.fn_mode.call(())
    }

    pub fn line(&self, expr: &str) -> LuaResult<i64> {
        self.fn_line.call(expr)
    }

    pub fn setreg(&self, reg: &str, value: &str) -> LuaResult<()> {
        self.fn_setreg.call((reg, value))
    }

    pub fn set_hl(&self, ns_id: i64, name: &str, spec: &LuaTable) -> LuaResult<()> {
        self.set_hl.call((ns_id, name, spec))
    }

    pub fn get_hl(&self, ns_id: i64, opts: &LuaTable) -> LuaResult<LuaTable> {
        self.get_hl.call((ns_id, opts))
    }

    pub fn win_call(&self, win: i64, callback: LuaFunction) -> LuaResult<()> {
        self.win_call.call((win, callback))
    }

    pub fn tabpage_list_wins(&self, tabpage: i64) -> LuaResult<Vec<i64>> {
        self.tabpage_list_wins.call(tabpage)
    }

    pub fn get_mode(&self) -> LuaResult<String> {
        let tbl: LuaTable = self.get_mode.call(())?;
        tbl.get("mode")
    }

    pub fn feedkeys(&self, keys: &str, mode: &str, escape_ks: bool) -> LuaResult<()> {
        let termcodes: LuaString = self.replace_termcodes.call((keys, true, false, true))?;
        self.feedkeys.call((termcodes, mode, escape_ks))
    }

    pub fn schedule(&self, callback: LuaFunction) -> LuaResult<()> {
        self.schedule.call(callback)
    }

    pub fn defer_fn(&self, callback: LuaFunction, timeout_ms: u64) -> LuaResult<()> {
        self.defer_fn.call((callback, timeout_ms))
    }

    pub fn termopen(&self, cmd: &str, opts: &LuaTable) -> LuaResult<i64> {
        self.fn_termopen.call((cmd, opts))
    }

    pub fn prompt_setprompt(&self, buf: i64, prompt: &str) -> LuaResult<()> {
        self.fn_prompt_setprompt.call((buf, prompt))
    }

    pub fn getcharstr(&self) -> LuaResult<LuaString> {
        self.fn_getcharstr.call(())
    }

    pub fn keytrans(&self, raw: &LuaString) -> LuaResult<String> {
        self.fn_keytrans.call(raw)
    }

    pub fn complete(&self, startcol: i64, matches: Vec<LuaTable>) -> LuaResult<()> {
        self.fn_complete.call((startcol, matches))
    }

    pub fn v_count(&self) -> LuaResult<i64> {
        self.vim_v.get("count")
    }

    pub fn treesitter_start(&self, buf: i64, lang: &str) -> LuaResult<()> {
        self.ts_start.call((buf, lang))
    }

    pub fn treesitter_stop(&self, buf: i64) -> LuaResult<()> {
        self.ts_stop.call(buf)
    }

    pub fn treesitter_get_lang(&self, ft: &str) -> LuaResult<Option<String>> {
        self.ts_lang_get_lang.call(ft)
    }

    /// Return `true` only when the parser is genuinely installed and inspectable
    /// (unlike `vim.treesitter.language.add`, which lazily returns `true` in Neovim 0.13).
    pub fn treesitter_lang_installed(&self, lang: &str) -> bool {
        self.ts_lang_inspect.call::<LuaValue>(lang).is_ok()
    }

    pub fn treesitter_is_active(&self, buf: i64) -> bool {
        self.ts_highlighter_active
            .get::<LuaValue>(buf)
            .is_ok_and(|v| !matches!(v, LuaValue::Nil))
    }

    pub fn treesitter_get_node(
        &self,
        lua: &Lua,
        buf: i64,
        row0: i64,
        col0: i64,
    ) -> LuaResult<LuaValue> {
        let pos = lua.create_sequence_from([row0, col0])?;
        let opts = lua.create_table_with_capacity(0, 2)?;
        opts.set("bufnr", buf)?;
        opts.set("pos", pos)?;
        self.ts_get_node.call(opts)
    }

    pub fn rtp_prepend(&self, path: &str) -> LuaResult<()> {
        let current: Vec<String> = self.opt_rtp.call_method("get", ())?;
        if current.iter().any(|p| p == path) {
            return Ok(());
        }
        self.opt_rtp.call_method("prepend", path)
    }

    pub fn lsp_get_clients(&self, lua: &Lua, buf: i64, name: &str) -> LuaResult<Vec<LuaTable>> {
        let filter = lua.create_table_with_capacity(0, 2)?;
        filter.set("bufnr", buf)?;
        if !name.is_empty() {
            filter.set("name", name)?;
        }
        self.lsp_get_clients.call(filter)
    }

    pub fn lsp_make_position_params(&self, win: i64, offset_encoding: &str) -> LuaResult<LuaTable> {
        self.lsp_make_position_params.call((win, offset_encoding))
    }

    pub fn lsp_uri_to_fname(&self, uri: &str) -> LuaResult<String> {
        self.lsp_uri_to_fname.call(uri)
    }

    pub fn lsp_uri_from_fname(&self, path: &str) -> LuaResult<String> {
        self.lsp_uri_from_fname.call(path)
    }

    pub fn get_keymap(&self, mode: &str) -> LuaResult<Vec<LuaTable>> {
        self.get_keymap.call(mode)
    }

    pub fn buf_get_keymap(&self, buf: i64, mode: &str) -> LuaResult<Vec<LuaTable>> {
        self.buf_get_keymap.call((buf, mode))
    }

    /// Normalize a keymap `lhs` by expanding `<leader>` / `<localleader>` and canonicalizing
    /// termcodes via `nvim_replace_termcodes` + `keytrans`.
    pub fn normalize_lhs(&self, lhs: &str) -> LuaResult<String> {
        let leader: String = self
            .vim_g
            .get::<Option<String>>("mapleader")?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "\\".to_string());
        let localleader: String = self
            .vim_g
            .get::<Option<String>>("maplocalleader")?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "\\".to_string());

        let expanded = expand_leaders(lhs, &leader, &localleader);
        let termcodes: LuaString = self.replace_termcodes.call((expanded, true, true, true))?;
        self.fn_keytrans.call(termcodes)
    }

    pub fn diagnostic_counts(&self, buf: i64) -> LuaResult<DiagCounts> {
        let counts: LuaTable = self.diagnostic_count.call(buf)?;
        Ok(DiagCounts {
            errors: counts.get(self.diagnostic_err_key).unwrap_or(0),
            warnings: counts.get(self.diagnostic_warn_key).unwrap_or(0),
        })
    }

    pub fn loaded_core_module(&self, name: &str) -> LuaResult<Option<LuaTable>> {
        let core: LuaValue = self.package_loaded.get("nvim_core")?;
        let LuaValue::Table(core_tbl) = core else {
            return Ok(None);
        };
        let module: LuaValue = core_tbl.get(name)?;
        match module {
            LuaValue::Table(tbl) => Ok(Some(tbl)),
            _ => Ok(None),
        }
    }

    pub fn notify_info(&self, msg: &str) -> LuaResult<()> {
        let _ = self.notify.call::<()>((msg, 2)); // vim.log.levels.INFO == 2
        Ok(())
    }

    pub fn notify_warn(&self, msg: &str) -> LuaResult<()> {
        let _ = self.notify.call::<()>((msg, 3)); // vim.log.levels.WARN == 3
        Ok(())
    }

    pub fn ui_input(&self, opts: &LuaTable, on_confirm: LuaFunction) -> LuaResult<()> {
        self.ui_input.call((opts, on_confirm))
    }

    pub fn ui_select(
        &self,
        items: Vec<String>,
        opts: &LuaTable,
        on_choice: LuaFunction,
    ) -> LuaResult<()> {
        self.ui_select.call((items, opts, on_choice))
    }

    pub fn detect_filetype(&self, lua: &Lua, path: &str) -> LuaResult<String> {
        let opts = lua.create_table_with_capacity(0, 1)?;
        opts.set("filename", path)?;
        let ft: Option<String> = self.filetype_match.call(opts)?;
        Ok(ft.unwrap_or_default())
    }

    /// Open `path` in the main non-floating editor window, optionally jumping to 1-based `(line, col)`.
    pub fn open_in_editor(
        &self,
        lua: &Lua,
        path: &str,
        line: Option<i64>,
        col: Option<i64>,
    ) -> LuaResult<()> {
        if let Some(target) = self.find_editor_win(lua, None)? {
            self.set_current_win(target)?;
        } else {
            self.cmd("rightbelow vsplit")?;
        }
        let escaped = self.fnameescape(path)?;
        self.cmd(&format!("edit {escaped}"))?;
        let _ = self.cmd("redrawtabline");

        if let Some(l) = line.filter(|&l| l > 0) {
            let win = self.get_current_win()?;
            let buf = self.win_get_buf(win)?;
            let max_line = self.buf_line_count(buf)?.max(1);
            let target_line = l.min(max_line);
            let target_col = col.unwrap_or(1).saturating_sub(1).max(0);
            let _ = self.win_set_cursor(lua, win, target_line, target_col);
            let _ = self.cmd("normal! zz");
        }
        Ok(())
    }

    /// Find the first non-floating, normal editor window (excluding `exclude_win` and `nvim_core_tree`).
    pub fn find_editor_win(&self, lua: &Lua, exclude_win: Option<i64>) -> LuaResult<Option<i64>> {
        for win in self.list_wins()? {
            if Some(win) == exclude_win {
                continue;
            }
            let cfg = self.win_get_config(win)?;
            let rel: Option<String> = cfg.get("relative")?;
            if rel.as_deref().is_some_and(|r| !r.is_empty()) {
                continue;
            }
            let buf = self.win_get_buf(win)?;
            let buftype = self.get_buf_option_str(lua, buf, "buftype")?;
            let filetype = self.get_buf_option_str(lua, buf, "filetype")?;
            if buftype.is_empty() && filetype != "nvim_core_tree" {
                return Ok(Some(win));
            }
        }
        Ok(None)
    }
}

/// Ensure `NvimApi` is initialized once in `lua`'s `AppData` and return a cheap `Rc` handle.
///
/// Cloning the `Rc` releases `mlua`'s `AppData` borrow immediately (with only a single
/// non-atomic refcount bump) so re-entrant callbacks (such as `vim.ui.input`, `vim.ui.select`,
/// or autocmds fired by `vim.cmd`) never panic with `cannot mutably borrow app data container`.
pub fn api(lua: &Lua) -> LuaResult<Rc<NvimApi>> {
    if let Some(existing) = lua.app_data_ref::<Rc<NvimApi>>() {
        return Ok(Rc::clone(&existing));
    }
    let instance = Rc::new(NvimApi::from_lua(lua)?);
    let cloned = Rc::clone(&instance);
    lua.set_app_data(instance);
    Ok(cloned)
}

fn expand_leaders(lhs: &str, leader: &str, localleader: &str) -> String {
    let mut out = String::with_capacity(lhs.len());
    let mut rest = lhs;
    while !rest.is_empty() {
        if rest.len() >= 8 && rest.is_char_boundary(8) && rest[..8].eq_ignore_ascii_case("<leader>")
        {
            out.push_str(leader);
            rest = &rest[8..];
        } else if rest.len() >= 13
            && rest.is_char_boundary(13)
            && rest[..13].eq_ignore_ascii_case("<localleader>")
        {
            out.push_str(localleader);
            rest = &rest[13..];
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_leaders_replaces_case_insensitively() {
        assert_eq!(expand_leaders("<leader>e", " ", "\\"), " e");
        assert_eq!(expand_leaders("<Leader>sf", " ", "\\"), " sf");
        assert_eq!(expand_leaders("<LocalLeader>r", " ", ","), ",r");
        assert_eq!(expand_leaders("<C-/>", " ", "\\"), "<C-/>");
    }
}
