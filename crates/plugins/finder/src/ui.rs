//! Fuzzy file finder & live grep UI built with `nvim_ui` layout and components.

use std::path::Path;

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    components::{Input, InputOpts, Menu, MenuOpts, Preview, PreviewOpts},
    layout::{Layout, Size, WinRect},
    renderer::PaneView,
};

use crate::FinderPlugin;

const PANE_INPUT: &str = "input";
const PANE_LIST: &str = "list";
const PANE_PREVIEW: &str = "preview";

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
    input: Option<Input>,
    menu: Option<Menu>,
    preview: Option<Preview>,
    augroup: Option<i64>,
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
            input: None,
            menu: None,
            preview: None,
            augroup: None,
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

fn finder_layout() -> Layout {
    Layout::vertical(2).pane(PANE_INPUT, Size::Fixed(1)).split(
        Size::Fill,
        Layout::horizontal(2)
            .pane(PANE_LIST, Size::Percent(0.45))
            .pane(PANE_PREVIEW, Size::Fill),
    )
}

fn compute_area(lua: &Lua) -> LuaResult<WinRect> {
    let api = nvim::api(lua)?;
    let ui_w = api.get_global_int(lua, "columns")?;
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    let ui_h = (lines - cmdheight - 1).max(10);
    let area = WinRect::centered(ui_w, ui_h, 0.8, 0.72);
    // Leave room for rounded borders around the outer panes.
    Ok(WinRect {
        row: area.row,
        col: area.col,
        width: area.width.max(40),
        height: area.height.max(10),
    })
}

fn ui_is_open(lua: &Lua) -> bool {
    let Ok(st) = nvim::state_ref::<FinderState>(lua) else {
        return false;
    };
    let Some(menu) = st.menu.clone() else {
        return false;
    };
    drop(st);
    menu.popup().is_valid(lua).unwrap_or(false)
}

fn render_preview(lua: &Lua) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }

    let (preview, mode, root, selected_item) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        let Some(preview) = st.preview.clone() else {
            return Ok(());
        };
        let item = st
            .selected
            .checked_sub(1)
            .and_then(|idx| st.matches.get(idx))
            .cloned();
        (preview, st.mode, st.root.clone().unwrap_or_default(), item)
    };

    let Some(match_item) = selected_item else {
        let msg = if mode == FinderMode::Grep {
            "Type to search file contents."
        } else {
            "No matching files."
        };
        return preview.set_message(lua, msg, "Comment");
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

    let skip_binary = FinderPlugin::settings(lua).get(crate::keys::SKIP_BINARY);
    match crate::read_preview_with_options(&abs_path, max_lines, skip_binary) {
        Err(err) => {
            let err_lines: Vec<StyledLine> = format!("Preview error: {err}")
                .lines()
                .enumerate()
                .map(|(idx, text)| {
                    if idx == 0 {
                        StyledLine::styled(text, "DiagnosticError")
                    } else {
                        StyledLine::plain(text)
                    }
                })
                .collect();
            let view = PaneView::from_lines(err_lines).with_filetype("");
            preview.set_view(lua, &view)
        }
        Ok(crate::PreviewContent::Binary) => {
            preview.set_message(lua, "(binary file - preview skipped)", "Comment")
        }
        Ok(crate::PreviewContent::Text(lines)) => {
            if lines.is_empty() {
                return preview.set_message(lua, "(empty file)", "Comment");
            }

            let match_line = (mode == FinderMode::Grep)
                .then_some(match_item.line)
                .flatten()
                .filter(|l| *l >= 1 && *l <= lines.len());

            let styled: Vec<StyledLine> = lines
                .into_iter()
                .enumerate()
                .map(|(idx, text)| {
                    if match_line == Some(idx + 1) {
                        StyledLine::styled(text, "Search")
                    } else {
                        StyledLine::plain(text)
                    }
                })
                .collect();

            let ft = nvim::api(lua)?.detect_filetype(lua, &abs_path)?;
            let mut view = PaneView::from_lines(styled).with_filetype(ft);
            if let Some(l) = match_line {
                view = view.with_cursor_row(l);
            }
            preview.set_view(lua, &view)?;
            if let Some(l) = match_line {
                preview.scroll_to_center(lua, l)?;
            }
            Ok(())
        }
    }
}

fn render_results(lua: &Lua) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }

    let (menu, mode, matches, selected) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        let Some(menu) = st.menu.clone() else {
            return Ok(());
        };
        (menu, st.mode, st.matches.clone(), st.selected)
    };

    if matches.is_empty() {
        let msg = if mode == FinderMode::Grep {
            "(no content matches)"
        } else {
            "(no matches)"
        };
        menu.set_items(lua, vec![StyledLine::styled(msg, "Comment")], None)?;
        nvim::state_mut::<FinderState>(lua)?.selected = 1;
        return render_preview(lua);
    }

    let mut lines = Vec::with_capacity(matches.len());
    if mode == FinderMode::Grep {
        for item in &matches {
            let line_num = item.line.unwrap_or(1);
            let loc = format!("{}:{}", item.rel_path, line_num);
            let snippet = item.text.as_deref().unwrap_or("").trim();
            lines.push(
                StyledLine::plain(" ")
                    .push_styled(loc, "Comment")
                    .push_plain(format!("  {snippet}")),
            );
        }
    } else {
        for item in &matches {
            if let Some(slash) = item.rel_path.rfind('/') {
                if slash > 0 {
                    let (dir, name) = item.rel_path.split_at(slash + 1);
                    lines.push(
                        StyledLine::plain(" ")
                            .push_styled(dir, "Comment")
                            .push_plain(name),
                    );
                    continue;
                }
            }
            lines.push(StyledLine::plain(format!(" {}", item.rel_path)));
        }
    }

    let clamped = selected.clamp(1, matches.len());
    nvim::state_mut::<FinderState>(lua)?.selected = clamped;
    menu.set_items(lua, lines, Some(clamped))?;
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
    let (menu, len) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        let Some(menu) = st.menu.clone() else {
            return Ok(());
        };
        (menu, st.matches.len())
    };
    if len == 0 {
        return Ok(());
    }

    let next = menu.move_cursor(lua, delta, len)?;
    nvim::state_mut::<FinderState>(lua)?.selected = next;
    render_preview(lua)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let (input, menu, preview, augroup) = {
        let mut st = nvim::state_mut::<FinderState>(lua)?;
        if st.closing {
            return Ok(());
        }
        st.closing = true;
        (
            st.input.take(),
            st.menu.take(),
            st.preview.take(),
            st.augroup.take(),
        )
    };

    let api = nvim::api(lua)?;
    let _ = api.cmd("stopinsert");
    if let Some(group) = augroup {
        let _ = api.del_augroup_by_id(group);
    }
    drop(api);

    if let Some(input) = input {
        input.close(lua)?;
    }
    if let Some(preview) = preview {
        preview.close(lua)?;
    }
    if let Some(menu) = menu {
        menu.close(lua)?;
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

fn open_mode(lua: &Lua, mode: FinderMode, title: &str, root_arg: Option<String>) -> LuaResult<()> {
    if ui_is_open(lua) {
        return close_inner(lua);
    }

    let root = match root_arg {
        Some(r) if !r.is_empty() => r,
        _ => nvim::api(lua)?.getcwd()?,
    };
    let all_files = crate::collect_files(
        &root,
        FinderPlugin::settings(lua).get(crate::keys::SHOW_HIDDEN),
    );

    let area = compute_area(lua)?;
    let layout = finder_layout();
    let rects = layout.compute(area);
    let input_rect = rects.get(PANE_INPUT).copied().unwrap_or(area);
    let list_rect = rects.get(PANE_LIST).copied().unwrap_or(area);
    let preview_rect = rects.get(PANE_PREVIEW).copied().unwrap_or(area);

    let menu = Menu::open(
        lua,
        list_rect,
        MenuOpts::default().with_title("Results").focus(false),
    )?;
    let preview = Preview::open(
        lua,
        preview_rect,
        PreviewOpts::default().with_title("Preview"),
    )?;
    let input = Input::open(
        lua,
        input_rect,
        InputOpts::default()
            .with_title(title)
            .with_prompt("> ")
            .start_insert(true),
    )?;

    let input_win = input.popup().win;
    let list_win = menu.popup().win;
    let preview_win = preview.popup().win;

    let api = nvim::api(lua)?;
    let augroup =
        api.create_augroup(lua, &format!("NvimCoreFinder_{}", input.popup().buf), true)?;
    drop(api);

    input.on_change(
        lua,
        augroup,
        lua.create_function(|lua, query: String| set_query_inner(lua, &query))?,
    )?;
    input.on_submit(
        lua,
        lua.create_function(|lua, _query: String| open_selected_inner(lua))?,
    )?;
    input.on_cancel(lua, lua.create_function(|lua, ()| close_inner(lua))?)?;

    for mode_key in ["i", "n"] {
        input.popup().bind_keymap(
            lua,
            mode_key,
            "<C-c>",
            lua.create_function(|lua, ()| close_inner(lua))?,
        )?;
        input.popup().bind_keymap(
            lua,
            mode_key,
            "<C-n>",
            lua.create_function(|lua, ()| move_inner(lua, 1))?,
        )?;
        input.popup().bind_keymap(
            lua,
            mode_key,
            "<C-p>",
            lua.create_function(|lua, ()| move_inner(lua, -1))?,
        )?;
        input.popup().bind_keymap(
            lua,
            mode_key,
            "<Down>",
            lua.create_function(|lua, ()| move_inner(lua, 1))?,
        )?;
        input.popup().bind_keymap(
            lua,
            mode_key,
            "<Up>",
            lua.create_function(|lua, ()| move_inner(lua, -1))?,
        )?;
    }

    let resize_input = input.clone();
    let resize_menu = menu.clone();
    let resize_preview = preview.clone();
    let resize_layout = layout;
    let resize_opts = lua.create_table_with_capacity(0, 2)?;
    resize_opts.set("group", augroup)?;
    resize_opts.set(
        "callback",
        lua.create_function(move |lua, ()| {
            if !ui_is_open(lua) {
                return Ok(());
            }
            let next_area = compute_area(lua)?;
            let next_rects = resize_layout.compute(next_area);
            if let Some(r) = next_rects.get(PANE_INPUT) {
                resize_input.set_rect(lua, *r)?;
            }
            if let Some(r) = next_rects.get(PANE_LIST) {
                resize_menu.set_rect(lua, *r)?;
            }
            if let Some(r) = next_rects.get(PANE_PREVIEW) {
                resize_preview.set_rect(lua, *r)?;
            }
            Ok(())
        })?,
    )?;
    nvim::api(lua)?.create_autocmd("VimResized", &resize_opts)?;

    let close_opts = lua.create_table_with_capacity(0, 2)?;
    close_opts.set("group", augroup)?;
    close_opts.set(
        "callback",
        lua.create_function(move |lua, ev: LuaTable| {
            let matched: Option<String> = ev.get("match")?;
            if let Some(win_id) = matched.and_then(|s| s.parse::<i64>().ok()) {
                if win_id == input_win || win_id == list_win || win_id == preview_win {
                    close_inner(lua)?;
                }
            }
            Ok(())
        })?,
    )?;
    nvim::api(lua)?.create_autocmd("WinClosed", &close_opts)?;

    {
        let mut st = nvim::state_mut::<FinderState>(lua)?;
        st.mode = mode;
        st.root = Some(root);
        st.all_files = all_files;
        st.input = Some(input);
        st.menu = Some(menu);
        st.preview = Some(preview);
        st.augroup = Some(augroup);
        st.matches.clear();
        st.selected = 1;
    }

    set_query_inner(lua, "")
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
