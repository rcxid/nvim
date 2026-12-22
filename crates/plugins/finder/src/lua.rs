//! Fuzzy file finder & live grep UI implemented in Rust via `crate::nvim::NvimApi`.

use std::path::Path;

use anyhow::Context;
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::split_float;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinderMode {
    Files,
    Grep,
}

#[derive(Debug, Clone)]
struct ResultItem {
    rel_path: String,
    line: Option<usize>,
    col: Option<usize>,
    text: Option<String>,
}

struct FinderState {
    ui: Option<LuaTable>,
    prompt_win: Option<i64>,
    root: Option<String>,
    mode: FinderMode,
    all_files: Vec<String>,
    matches: Vec<ResultItem>,
    selected: usize,
    closing: bool,
}

impl Default for FinderState {
    fn default() -> Self {
        Self {
            ui: None,
            prompt_win: None,
            root: None,
            mode: FinderMode::Files,
            all_files: Vec::new(),
            matches: Vec::new(),
            selected: 1,
            closing: false,
        }
    }
}

fn ensure_state(lua: &Lua) {
    if lua.app_data_ref::<FinderState>().is_none() {
        lua.set_app_data(FinderState::default());
    }
}

fn effective_max_results(lua: &Lua) -> usize {
    let n = FinderPlugin::settings(lua).get(crate::keys::MAX_RESULTS);
    // safe: clamped to 10..=500 before casting to usize.
    if n >= 10 { (n.min(500)) as usize } else { 100 }
}

fn effective_preview_lines(lua: &Lua) -> usize {
    let n = FinderPlugin::settings(lua).get(crate::keys::PREVIEW_LINES);
    // safe: clamped to 20..=500 before casting to usize.
    if n >= 20 { (n.min(500)) as usize } else { 200 }
}

fn effective_show_hidden(lua: &Lua) -> bool {
    FinderPlugin::settings(lua).get(crate::keys::SHOW_HIDDEN)
}

fn effective_skip_binary(lua: &Lua) -> bool {
    FinderPlugin::settings(lua).get(crate::keys::SKIP_BINARY)
}

fn ui_is_open(lua: &Lua) -> bool {
    let Ok(st) = nvim::state_ref::<FinderState>(lua) else {
        return false;
    };
    let Some(ui) = st.ui.clone() else {
        return false;
    };
    drop(st);
    ui.get::<LuaFunction>("is_open")
        .and_then(|f| f.call::<bool>(()))
        .unwrap_or(false)
}

fn make_hl(lua: &Lua, line: i64, col_start: i64, col_end: i64, group: &str) -> LuaResult<LuaTable> {
    let hl = lua.create_table_with_capacity(0, 4)?;
    hl.set("line", line)?;
    hl.set("col_start", col_start)?;
    hl.set("col_end", col_end)?;
    hl.set("group", group)?;
    Ok(hl)
}

fn set_pane_lines(
    ui: &LuaTable,
    side: &str,
    lines: Vec<String>,
    hls: Option<LuaTable>,
) -> LuaResult<()> {
    let set_lines: LuaFunction = ui.get("set_lines")?;
    set_lines.call((side, lines, hls))
}

fn render_preview(lua: &Lua) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }

    let (ui, mode, root, selected_item) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        let item = st
            .selected
            .checked_sub(1)
            .and_then(|idx| st.matches.get(idx))
            .cloned();
        (
            st.ui
                .clone()
                .context("finder UI is not open")
                .map_err(nvim::to_lua_err)?,
            st.mode,
            st.root.clone().unwrap_or_default(),
            item,
        )
    };

    let right_buf: i64 = ui.get("right_buf")?;
    let right_win: i64 = ui.get("right_win")?;

    let Some(match_item) = selected_item else {
        let msg = if mode == FinderMode::Grep {
            "Type to search file contents."
        } else {
            "No matching files."
        };
        nvim::api(lua)?.set_buf_option(lua, right_buf, "filetype", "")?;
        // safe: static ASCII message length fits well within i64.
        let hls = lua.create_sequence_from([make_hl(lua, 0, 0, msg.len() as i64, "Comment")?])?;
        return set_pane_lines(&ui, "right", vec![msg.to_string()], Some(hls));
    };

    let abs_path = Path::new(&root)
        .join(&match_item.rel_path)
        .to_string_lossy()
        .to_string();
    let mut max_lines = effective_preview_lines(lua);
    if mode == FinderMode::Grep {
        if let Some(l) = match_item.line {
            if l > max_lines {
                max_lines = l + 50;
            }
        }
    }

    let skip_binary = effective_skip_binary(lua);
    match crate::read_preview_with_options(&abs_path, max_lines, skip_binary) {
        Err(err) => {
            let err_lines: Vec<String> = format!("Preview error: {err}")
                .lines()
                .map(ToString::to_string)
                .collect();
            // safe: single preview error line byte length fits well within i64.
            let first_len = err_lines.first().map_or(0, |s| s.len()) as i64;
            nvim::api(lua)?.set_buf_option(lua, right_buf, "filetype", "")?;
            let hls =
                lua.create_sequence_from([make_hl(lua, 0, 0, first_len, "DiagnosticError")?])?;
            set_pane_lines(&ui, "right", err_lines, Some(hls))
        }
        Ok(crate::PreviewContent::Binary) => {
            let msg = "(binary file - preview skipped)";
            nvim::api(lua)?.set_buf_option(lua, right_buf, "filetype", "")?;
            let hls =
                // safe: static ASCII message length fits well within i64.
                lua.create_sequence_from([make_hl(lua, 0, 0, msg.len() as i64, "Comment")?])?;
            set_pane_lines(&ui, "right", vec![msg.to_string()], Some(hls))
        }
        Ok(crate::PreviewContent::Text(lines)) => {
            if lines.is_empty() {
                let msg = "(empty file)";
                nvim::api(lua)?.set_buf_option(lua, right_buf, "filetype", "")?;
                let hls =
                    // safe: static ASCII message length fits well within i64.
                    lua.create_sequence_from([make_hl(lua, 0, 0, msg.len() as i64, "Comment")?])?;
                return set_pane_lines(&ui, "right", vec![msg.to_string()], Some(hls));
            }

            let hls = if mode == FinderMode::Grep {
                match match_item.line {
                    Some(l) if l >= 1 && l <= lines.len() => {
                        Some(lua.create_sequence_from([make_hl(
                            lua,
                            // safe: `l` is guarded by `1 <= l <= lines.len()`, which fits well within i64.
                            (l - 1) as i64,
                            0,
                            lines[l - 1].len() as i64,
                            "Search",
                        )?])?)
                    }
                    _ => None,
                }
            } else {
                None
            };

            set_pane_lines(&ui, "right", lines.clone(), hls)?;
            let api = nvim::api(lua)?;
            let ft = api.detect_filetype(lua, &abs_path)?;
            api.set_buf_option(lua, right_buf, "filetype", ft)?;

            if mode == FinderMode::Grep {
                if let Some(l) = match_item.line {
                    if l >= 1 && l <= lines.len() {
                        // safe: `l` is guarded by `1 <= l <= lines.len()`, which fits well within i64.
                        let _ = api.win_set_cursor(lua, right_win, l as i64, 0);
                        let vim: LuaTable = lua.globals().get("vim")?;
                        let api_tbl: LuaTable = vim.get("api")?;
                        let win_call: LuaFunction = api_tbl.get("nvim_win_call")?;
                        let _ = win_call.call::<()>((
                            right_win,
                            lua.create_function(|lua, ()| {
                                let _ = nvim::api(lua)?.cmd("normal! zz");
                                Ok(())
                            })?,
                        ));
                    }
                }
            }
            Ok(())
        }
    }
}

fn render_results(lua: &Lua) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }

    let (ui, mode, matches, selected) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        (
            st.ui
                .clone()
                .context("finder UI is not open")
                .map_err(nvim::to_lua_err)?,
            st.mode,
            st.matches.clone(),
            st.selected,
        )
    };

    if matches.is_empty() {
        let msg = if mode == FinderMode::Grep {
            "(no content matches)"
        } else {
            "(no matches)"
        };
        // safe: static ASCII message length fits well within i64.
        let hls = lua.create_sequence_from([make_hl(lua, 0, 0, msg.len() as i64, "Comment")?])?;
        set_pane_lines(&ui, "left", vec![msg.to_string()], Some(hls))?;
        nvim::state_mut::<FinderState>(lua)?.selected = 1;
        return render_preview(lua);
    }

    let mut lines = Vec::with_capacity(matches.len());
    let hls = lua.create_table()?;
    let mut hl_idx = 1;

    if mode == FinderMode::Grep {
        for (idx, item) in matches.iter().enumerate() {
            let line_num = item.line.unwrap_or(1);
            let loc = format!("{}:{}", item.rel_path, line_num);
            let snippet = item.text.as_deref().unwrap_or("").trim();
            lines.push(format!(" {loc}  {snippet}"));
            hls.set(
                hl_idx,
                // safe: result index and `loc` byte length fit well within i64.
                make_hl(lua, idx as i64, 1, (1 + loc.len()) as i64, "Comment")?,
            )?;
            hl_idx += 1;
        }
    } else {
        for (idx, item) in matches.iter().enumerate() {
            lines.push(format!(" {}", item.rel_path));
            if let Some(slash) = item.rel_path.rfind('/') {
                if slash > 0 {
                    hls.set(
                        hl_idx,
                        // safe: result index and path byte offset fit well within i64.
                        make_hl(lua, idx as i64, 1, (slash + 2) as i64, "Comment")?,
                    )?;
                    hl_idx += 1;
                }
            }
        }
    }

    set_pane_lines(&ui, "left", lines, Some(hls))?;
    let clamped = selected.clamp(1, matches.len());
    nvim::state_mut::<FinderState>(lua)?.selected = clamped;

    let left_win: i64 = ui.get("left_win")?;
    // safe: `clamped` is in `1..=matches.len()`, which fits well within i64.
    nvim::api(lua)?.win_set_cursor(lua, left_win, clamped as i64, 0)?;
    render_preview(lua)
}

fn set_query_inner(lua: &Lua, query: &str) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }
    let max_results = effective_max_results(lua);
    let (mode, root, all_files) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        (
            st.mode,
            st.root.clone().unwrap_or_default(),
            st.all_files.clone(),
        )
    };

    let matches: Vec<ResultItem> = match mode {
        FinderMode::Grep => crate::grep_files(&root, &all_files, query, max_results)
            .into_iter()
            .map(|item| ResultItem {
                rel_path: item.rel_path,
                line: Some(item.line),
                col: Some(item.col),
                text: Some(item.text),
            })
            .collect(),
        FinderMode::Files => crate::match_files(&all_files, query, max_results)
            .into_iter()
            .map(|item| ResultItem {
                rel_path: item.rel_path,
                line: None,
                col: None,
                text: None,
            })
            .collect(),
    };

    {
        let mut st = nvim::state_mut::<FinderState>(lua)?;
        st.matches = matches;
        st.selected = 1;
    }

    render_results(lua)
}

fn move_inner(lua: &Lua, delta: isize) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }
    let (ui, next) = {
        let mut st = nvim::state_mut::<FinderState>(lua)?;
        let len = st.matches.len();
        if len == 0 {
            return Ok(());
        }
        let next = if delta >= 0 {
            let step = delta.unsigned_abs() % len;
            let current = st.selected.clamp(1, len);
            if current + step > len {
                current + step - len
            } else {
                current + step
            }
        } else {
            let step = delta.unsigned_abs() % len;
            let current = st.selected.clamp(1, len);
            if current <= step {
                current + len - step
            } else {
                current - step
            }
        };
        st.selected = next;
        (
            st.ui
                .clone()
                .context("finder UI is not open")
                .map_err(nvim::to_lua_err)?,
            // safe: `next` is guaranteed in `1..=matches.len()`, which fits well within i64.
            next as i64,
        )
    };

    let left_win: i64 = ui.get("left_win")?;
    nvim::api(lua)?.win_set_cursor(lua, left_win, next, 0)?;
    render_preview(lua)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let (prompt_win, ui_opt) = {
        let mut st = nvim::state_mut::<FinderState>(lua)?;
        if st.closing {
            return Ok(());
        }
        st.closing = true;
        (st.prompt_win.take(), st.ui.take())
    };

    {
        let api = nvim::api(lua)?;
        let _ = api.cmd("stopinsert");
        if let Some(pw) = prompt_win {
            if api.win_is_valid(pw).unwrap_or(false) {
                let _ = api.win_close(pw, true);
            }
        }
    }

    if let Some(ui) = ui_opt {
        if let Ok(close_fn) = ui.get::<LuaFunction>("close") {
            let _ = close_fn.call::<()>(());
        }
    }

    let mut st = nvim::state_mut::<FinderState>(lua)?;
    st.all_files.clear();
    st.matches.clear();
    st.selected = 1;
    st.closing = false;
    Ok(())
}

fn open_selected_inner(lua: &Lua) -> LuaResult<()> {
    let (abs_path, line, col) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        let Some(ref root) = st.root else {
            return Ok(());
        };
        let Some(item) = st.selected.checked_sub(1).and_then(|i| st.matches.get(i)) else {
            return Ok(());
        };
        let abs = Path::new(root)
            .join(&item.rel_path)
            .to_string_lossy()
            .to_string();
        // safe: file line/column numbers fit well within i64.
        (abs, item.line.map(|l| l as i64), item.col.map(|c| c as i64))
    };

    close_inner(lua)?;
    nvim::api(lua)?.open_in_editor(lua, &abs_path, line, col)
}

fn open_prompt_above_left(lua: &Lua, left_win: i64, title: &str) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let left_cfg = api.win_get_config(left_win)?;
    let row: i64 = left_cfg.get("row")?;
    let col: i64 = left_cfg.get("col")?;
    let width: i64 = left_cfg.get("width")?;

    let pbuf = api.create_buf(false, true)?;
    api.set_buf_option(lua, pbuf, "buftype", "nofile")?;
    api.set_buf_option(lua, pbuf, "bufhidden", "wipe")?;
    api.set_buf_option(lua, pbuf, "swapfile", false)?;

    let pcfg = lua.create_table_with_capacity(0, 9)?;
    pcfg.set("relative", "editor")?;
    pcfg.set("row", (row - 3).max(0))?;
    pcfg.set("col", col)?;
    pcfg.set("width", width)?;
    pcfg.set("height", 1)?;
    pcfg.set("style", "minimal")?;
    pcfg.set("border", "rounded")?;
    pcfg.set("title", format!(" {title} "))?;
    pcfg.set("title_pos", "left")?;

    let pwin = api.open_win(pbuf, true, &pcfg)?;
    api.set_win_option(
        lua,
        pwin,
        "winhighlight",
        "NormalFloat:Normal,FloatBorder:Normal,FloatTitle:Title",
    )?;

    nvim::state_mut::<FinderState>(lua)?.prompt_win = Some(pwin);

    let map_opts = lua.create_table_with_capacity(0, 3)?;
    map_opts.set("buffer", pbuf)?;
    map_opts.set("nowait", true)?;
    map_opts.set("silent", true)?;

    for mode in ["i", "n"] {
        api.keymap_set(
            mode,
            "<CR>",
            lua.create_function(|lua, ()| open_selected_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            mode,
            "<Esc>",
            lua.create_function(|lua, ()| close_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            mode,
            "<C-c>",
            lua.create_function(|lua, ()| close_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            mode,
            "<C-n>",
            lua.create_function(|lua, ()| move_inner(lua, 1))?,
            &map_opts,
        )?;
        api.keymap_set(
            mode,
            "<C-p>",
            lua.create_function(|lua, ()| move_inner(lua, -1))?,
            &map_opts,
        )?;
        api.keymap_set(
            mode,
            "<Down>",
            lua.create_function(|lua, ()| move_inner(lua, 1))?,
            &map_opts,
        )?;
        api.keymap_set(
            mode,
            "<Up>",
            lua.create_function(|lua, ()| move_inner(lua, -1))?,
            &map_opts,
        )?;
    }

    let augroup = api.create_augroup(lua, &format!("NvimCoreFinder_{pbuf}"), true)?;
    let events = lua.create_sequence_from(["TextChanged", "TextChangedI"])?;
    let text_opts = lua.create_table_with_capacity(0, 3)?;
    text_opts.set("group", augroup)?;
    text_opts.set("buffer", pbuf)?;
    text_opts.set(
        "callback",
        lua.create_function(move |lua, ()| {
            let lines = nvim::api(lua)?.buf_get_lines(pbuf, 0, 1, false)?;
            let query = lines.first().map(String::as_str).unwrap_or("");
            set_query_inner(lua, query)
        })?,
    )?;
    let vim: LuaTable = lua.globals().get("vim")?;
    let api_tbl: LuaTable = vim.get("api")?;
    let create_autocmd: LuaFunction = api_tbl.get("nvim_create_autocmd")?;
    create_autocmd.call::<i64>((events, text_opts))?;

    let close_opts = lua.create_table_with_capacity(0, 3)?;
    close_opts.set("group", augroup)?;
    close_opts.set("buffer", pbuf)?;
    close_opts.set(
        "callback",
        lua.create_function(move |lua, ev: LuaTable| {
            let matched: Option<String> = ev.get("match")?;
            if matched.and_then(|s| s.parse::<i64>().ok()) == Some(pwin) {
                close_inner(lua)?;
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("WinClosed", &close_opts)?;
    Ok(())
}

fn open_mode(lua: &Lua, mode: FinderMode, title: &str, root_arg: Option<String>) -> LuaResult<()> {
    if ui_is_open(lua) {
        return close_inner(lua);
    }

    let root = match root_arg {
        Some(r) if !r.is_empty() => r,
        _ => nvim::api(lua)?.getcwd()?,
    };
    let all_files = crate::collect_files(&root, effective_show_hidden(lua));

    let sf_opts = lua.create_table_with_capacity(0, 5)?;
    sf_opts.set("left_title", "Results")?;
    sf_opts.set("right_title", "Preview")?;
    sf_opts.set("left_ratio", 0.45)?;
    sf_opts.set("height_ratio", 0.65)?;
    sf_opts.set(
        "on_close",
        lua.create_function(|lua, ()| {
            let is_closing = nvim::state_ref::<FinderState>(lua)?.closing;
            if !is_closing {
                close_inner(lua)?;
            }
            Ok(())
        })?,
    )?;

    let ui = split_float::open(lua, Some(sf_opts))?;
    let left_win: i64 = ui.get("left_win")?;
    let right_win: i64 = ui.get("right_win")?;

    {
        let api = nvim::api(lua)?;
        for win in [left_win, right_win] {
            let cfg = api.win_get_config(win)?;
            let row: i64 = cfg.get("row")?;
            cfg.set("row", row + 2)?;
            api.win_set_config(win, &cfg)?;
        }
    }

    {
        let mut st = nvim::state_mut::<FinderState>(lua)?;
        st.mode = mode;
        st.root = Some(root);
        st.all_files = all_files;
        st.ui = Some(ui);
        st.matches.clear();
        st.selected = 1;
    }

    open_prompt_above_left(lua, left_win, title)?;
    set_query_inner(lua, "")?;
    let _ = nvim::api(lua)?.cmd("startinsert");
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;

    // Low-level APIs kept for direct callers and tests.
    tbl.set(
        "collect",
        lua.create_function(|lua, (root, show_hidden): (String, bool)| {
            let files = crate::collect_files(&root, show_hidden);
            lua.create_sequence_from(files)
        })?,
    )?;

    tbl.set(
        "match_files",
        lua.create_function(
            |lua, (files, query, max_results): (Vec<String>, String, usize)| {
                let matches = crate::match_files(&files, &query, max_results);
                let out = lua.create_table_with_capacity(matches.len(), 0)?;
                for (idx, item) in matches.into_iter().enumerate() {
                    let row = lua.create_table_with_capacity(0, 2)?;
                    row.set("rel_path", item.rel_path)?;
                    row.set("score", item.score)?;
                    out.set(idx + 1, row)?;
                }
                Ok(out)
            },
        )?,
    )?;

    tbl.set(
        "grep_files",
        lua.create_function(
            |lua, (root, files, query, max_results): (String, Vec<String>, String, usize)| {
                let matches = crate::grep_files(&root, &files, &query, max_results);
                let out = lua.create_table_with_capacity(matches.len(), 0)?;
                for (idx, item) in matches.into_iter().enumerate() {
                    let row = lua.create_table_with_capacity(0, 4)?;
                    row.set("rel_path", item.rel_path)?;
                    row.set("line", item.line)?;
                    row.set("col", item.col)?;
                    row.set("text", item.text)?;
                    out.set(idx + 1, row)?;
                }
                Ok(out)
            },
        )?,
    )?;

    tbl.set(
        "preview",
        lua.create_function(
            |lua, (path, max_lines, skip_binary): (String, usize, Option<bool>)| {
                let res =
                    crate::read_preview_with_options(&path, max_lines, skip_binary.unwrap_or(true))
                        .map_err(LuaError::runtime)?;
                match res {
                    crate::PreviewContent::Binary => {
                        let out = lua.create_table()?;
                        out.set("is_binary", true)?;
                        out.set("lines", lua.create_table()?)?;
                        Ok(out)
                    }
                    crate::PreviewContent::Text(lines) => {
                        let out = lua.create_table()?;
                        out.set("is_binary", false)?;
                        out.set("lines", lua.create_sequence_from(lines)?)?;
                        Ok(out)
                    }
                }
            },
        )?,
    )?;

    tbl.set(
        "set_query",
        lua.create_function(|lua, query: Option<String>| {
            set_query_inner(lua, query.as_deref().unwrap_or(""))
        })?,
    )?;
    tbl.set(
        "move",
        lua.create_function(|lua, delta: isize| move_inner(lua, delta))?,
    )?;
    tbl.set("close", lua.create_function(|lua, ()| close_inner(lua))?)?;
    tbl.set(
        "open_selected",
        lua.create_function(|lua, ()| open_selected_inner(lua))?,
    )?;
    tbl.set(
        "find_files",
        lua.create_function(|lua, root: Option<String>| {
            open_mode(lua, FinderMode::Files, "Find Files", root)
        })?,
    )?;
    tbl.set(
        "live_grep",
        lua.create_function(|lua, root: Option<String>| {
            open_mode(lua, FinderMode::Grep, "Live Grep", root)
        })?,
    )?;

    Ok(tbl)
}

pub struct FinderPlugin;

impl Plugin for FinderPlugin {
    const NAME: &'static str = crate::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(crate::plugin_spec())
    }
}
