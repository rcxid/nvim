//! `rust-analyzer` extension protocol actions and UI views for `nvim_rust`.

use std::rc::Rc;

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;
use nvim_ui::{
    components::{
        PagedList, PagedListOpts, Popup, PopupOpts, Toast, truncate_ellipsis, viewport_rect,
    },
    layout::WinRect,
};

use crate::core::{RunnableItem, format_cargo_command};

const RA_NAME: &str = "rust_analyzer";

struct RaContext {
    client: LuaTable,
    buf: i64,
    win: i64,
    offset_encoding: String,
}

fn find_ra_context(lua: &Lua) -> LuaResult<Option<RaContext>> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let win = api.get_current_win()?;
    let clients = api.lsp_get_clients(lua, buf, RA_NAME)?;
    let Some(client) = clients.into_iter().next() else {
        return Ok(None);
    };
    let offset_encoding = client
        .get::<Option<String>>("offset_encoding")?
        .unwrap_or_else(|| "utf-16".to_string());
    Ok(Some(RaContext {
        client,
        buf,
        win,
        offset_encoding,
    }))
}

fn send_ra_request(
    lua: &Lua,
    method: &str,
    use_position_params: bool,
    on_result: LuaFunction,
) -> LuaResult<()> {
    let Some(ctx) = find_ra_context(lua)? else {
        return Toast::warn(lua, "rust-analyzer is not attached to this buffer");
    };
    let api = nvim::api(lua)?;
    let params = if use_position_params {
        api.lsp_make_position_params(ctx.win, &ctx.offset_encoding)?
    } else {
        let path = api.buf_get_name(ctx.buf)?;
        let uri = api.lsp_uri_from_fname(&path)?;
        let td = lua.create_table_with_capacity(0, 1)?;
        td.set("uri", uri)?;
        let tbl = lua.create_table_with_capacity(0, 1)?;
        tbl.set("textDocument", td)?;
        tbl
    };
    let request_fn: LuaFunction = ctx.client.get("request")?;
    let method_owned = method.to_string();
    let cb = lua.create_function(move |lua, (err, result): (LuaValue, LuaValue)| {
        if !matches!(err, LuaValue::Nil) {
            let msg = match err {
                LuaValue::Table(t) => t
                    .get::<Option<String>>("message")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "request error".into()),
                _ => "request error".into(),
            };
            return Toast::error(lua, &format!("{method_owned}: {msg}"));
        }
        on_result.call::<()>(result)
    })?;
    let _ = request_fn.call::<LuaValue>((ctx.client, method, params, cb, ctx.buf))?;
    Ok(())
}

pub fn expand_macro(lua: &Lua) -> LuaResult<()> {
    let cb = lua.create_function(|lua, result: LuaValue| {
        let LuaValue::Table(tbl) = result else {
            return Toast::info(lua, "No macro expansion at cursor");
        };
        let name = tbl
            .get::<Option<String>>("name")?
            .unwrap_or_else(|| "Macro".into());
        let expansion = tbl.get::<Option<String>>("expansion")?.unwrap_or_default();
        if expansion.trim().is_empty() {
            return Toast::info(lua, "Macro expansion is empty");
        }

        let lines: Vec<String> = expansion.lines().map(str::to_string).collect();
        let vp = viewport_rect(lua)?;
        let width = 88.min((vp.width - 4).max(40));
        let height = i64::try_from(lines.len())
            .unwrap_or(12)
            .clamp(5, (vp.height - 6).max(6));
        let rect = WinRect {
            row: ((vp.height - height) / 2).max(1),
            col: ((vp.width - width) / 2).max(0),
            width,
            height,
        };
        let mut opts = PopupOpts::default()
            .with_title(format!("Expand Macro: {name}"))
            .focus(true);
        opts.namespace = "nvim_core_rust_macro";
        let popup = Popup::open(lua, rect, opts)?;
        let api = nvim::api(lua)?;
        api.set_buf_option(lua, popup.buf, "modifiable", true)?;
        api.buf_set_lines(popup.buf, 0, -1, false, lines)?;
        api.set_buf_option(lua, popup.buf, "modifiable", false)?;
        api.set_buf_option(lua, popup.buf, "filetype", "rust")?;
        drop(api);

        for lhs in ["q", "<Esc>"] {
            let p = popup.clone();
            popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| p.close(lua))?,
            )?;
        }
        Ok(())
    })?;
    send_ra_request(lua, "rust-analyzer/expandMacro", true, cb)
}

pub fn open_cargo(lua: &Lua) -> LuaResult<()> {
    let cb = lua.create_function(|lua, result: LuaValue| {
        let LuaValue::Table(tbl) = result else {
            return Toast::info(lua, "No Cargo.toml found for this file");
        };
        let Some(uri) = tbl.get::<Option<String>>("uri")? else {
            return Toast::info(lua, "No Cargo.toml URI returned");
        };
        let api = nvim::api(lua)?;
        let path = api.lsp_uri_to_fname(&uri)?;
        let escaped = api.fnameescape(&path)?;
        api.cmd(&format!("edit {escaped}"))
    })?;
    send_ra_request(lua, "rust-analyzer/openCargoToml", false, cb)
}

pub fn parent_module(lua: &Lua) -> LuaResult<()> {
    let cb = lua.create_function(|lua, result: LuaValue| {
        let loc_tbl = match result {
            LuaValue::Table(t) => {
                if let Ok(Some(first)) = t.get::<Option<LuaTable>>(1) {
                    first
                } else {
                    t
                }
            }
            _ => return Toast::info(lua, "No parent module found"),
        };
        let uri_opt = loc_tbl
            .get::<Option<String>>("uri")?
            .or(loc_tbl.get::<Option<String>>("targetUri")?);
        let Some(uri) = uri_opt else {
            return Toast::info(lua, "No parent module location returned");
        };
        let range = loc_tbl
            .get::<Option<LuaTable>>("range")?
            .or(loc_tbl.get::<Option<LuaTable>>("targetSelectionRange")?);
        let (row, col) = if let Some(r) = range {
            let start: LuaTable = r.get("start")?;
            let line: i64 = start.get::<Option<i64>>("line")?.unwrap_or(0);
            let ch: i64 = start.get::<Option<i64>>("character")?.unwrap_or(0);
            (line + 1, ch)
        } else {
            (1, 0)
        };
        let api = nvim::api(lua)?;
        let path = api.lsp_uri_to_fname(&uri)?;
        let escaped = api.fnameescape(&path)?;
        api.cmd(&format!("edit {escaped}"))?;
        let win = api.get_current_win()?;
        api.win_set_cursor(lua, win, row.max(1), col.max(0))
    })?;
    send_ra_request(lua, "experimental/parentModule", true, cb)
}

pub fn reload_workspace(lua: &Lua) -> LuaResult<()> {
    let cb = lua.create_function(|lua, _result: LuaValue| {
        Toast::success(lua, "rust-analyzer workspace reloaded")
    })?;
    send_ra_request(lua, "rust-analyzer/reloadWorkspace", false, cb)
}

fn parse_runnables(result: LuaValue) -> Vec<RunnableItem> {
    let LuaValue::Table(arr) = result else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in arr.sequence_values::<LuaTable>().flatten() {
        let label = entry
            .get::<Option<String>>("label")
            .ok()
            .flatten()
            .unwrap_or_default();
        let kind = entry
            .get::<Option<String>>("kind")
            .ok()
            .flatten()
            .unwrap_or_default();
        let Ok(Some(args_tbl)) = entry.get::<Option<LuaTable>>("args") else {
            continue;
        };
        let cargo_args = args_tbl
            .get::<Option<Vec<String>>>("cargoArgs")
            .ok()
            .flatten()
            .unwrap_or_default();
        let extra_args = args_tbl
            .get::<Option<Vec<String>>>("executableArgs")
            .ok()
            .flatten()
            .unwrap_or_default();
        let workspace_root = args_tbl
            .get::<Option<String>>("workspaceRoot")
            .ok()
            .flatten();
        if !label.is_empty() && !cargo_args.is_empty() {
            items.push(RunnableItem {
                label,
                kind,
                cargo_args,
                extra_args,
                workspace_root,
            });
        }
    }
    items
}

fn run_in_terminal(lua: &Lua, item: &RunnableItem) -> LuaResult<()> {
    let cmd = format_cargo_command(item);
    let full_cmd = match &item.workspace_root {
        Some(root) if !root.is_empty() => format!("cd '{}' && {cmd}", root.replace('\'', "'\\''")),
        _ => cmd,
    };
    let api = nvim::api(lua)?;
    api.cmd("botright 12new")?;
    let escaped = full_cmd.replace('\'', "''");
    api.cmd(&format!("call termopen('{escaped}')"))?;
    api.cmd("startinsert")
}

pub fn runnables(lua: &Lua) -> LuaResult<()> {
    let cb = lua.create_function(|lua, result: LuaValue| {
        let items = Rc::new(parse_runnables(result));
        if items.is_empty() {
            return Toast::info(lua, "No runnables found at cursor");
        }
        let render_items = Rc::clone(&items);
        let list = PagedList::open(
            lua,
            PagedListOpts::default()
                .with_title(format!("Rust Runnables ({})", items.len()))
                .with_hints("j/k h/l  <CR> run  q esc ")
                .with_namespace("nvim_core_rust_runnables"),
            items.len(),
            move |idx, selected, width| {
                let Some(item) = render_items.get(idx) else {
                    return StyledLine::plain("");
                };
                let label = truncate_ellipsis(&item.label, width.saturating_sub(14).max(12));
                StyledLine::empty()
                    .push_styled(
                        if selected { " ▸ " } else { "   " },
                        if selected { "Title" } else { "Normal" },
                    )
                    .push_styled(format!("{:<5}", item.kind), "Special")
                    .push_plain("  ")
                    .push_styled(label, if selected { "Title" } else { "Normal" })
            },
        )?;

        let l = list.clone();
        list.bind_action(
            lua,
            "<CR>",
            lua.create_function(move |lua, ()| {
                let target = l.selected_index().and_then(|i| items.get(i).cloned());
                l.close(lua)?;
                if let Some(item) = target {
                    run_in_terminal(lua, &item)?;
                }
                Ok(())
            })?,
        )?;
        Ok(())
    })?;
    send_ra_request(lua, "experimental/runnables", true, cb)
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set(
        "expand_macro",
        lua.create_function(|lua, ()| expand_macro(lua))?,
    )?;
    tbl.set(
        "open_cargo",
        lua.create_function(|lua, ()| open_cargo(lua))?,
    )?;
    tbl.set(
        "parent_module",
        lua.create_function(|lua, ()| parent_module(lua))?,
    )?;
    tbl.set(
        "reload_workspace",
        lua.create_function(|lua, ()| reload_workspace(lua))?,
    )?;
    tbl.set("runnables", lua.create_function(|lua, ()| runnables(lua))?)?;
    Ok(tbl)
}
