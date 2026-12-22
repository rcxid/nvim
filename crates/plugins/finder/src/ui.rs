//! Fuzzy file finder & live grep UI built with `nvim_ui`'s declarative `ViewLayout`.

use std::path::Path;

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    builder::{MountedView, View, ViewLayout},
    components::{InputOpts, MenuOpts, PreviewOpts},
    layout::{Size, WinRect},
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
    view: Option<MountedView>,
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
            view: None,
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

fn compute_area(lua: &Lua) -> LuaResult<WinRect> {
    let api = nvim::api(lua)?;
    let ui_w = api.get_global_int(lua, "columns")?;
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    let ui_h = (lines - cmdheight - 1).max(10);
    let area = WinRect::centered(ui_w, ui_h, 0.8, 0.72);
    Ok(WinRect {
        row: area.row,
        col: area.col,
        width: area.width.max(40),
        height: area.height.max(10),
    })
}

fn mounted_view(lua: &Lua) -> Option<MountedView> {
    let st = nvim::state_ref::<FinderState>(lua).ok()?;
    let view = st.view.clone()?;
    drop(st);
    view.is_open(lua).then_some(view)
}

fn render_preview(lua: &Lua) -> LuaResult<()> {
    let Some(view) = mounted_view(lua) else {
        return Ok(());
    };
    let Some(preview) = view.preview(PANE_PREVIEW) else {
        return Ok(());
    };

    let (mode, root, selected_item) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        let item = st
            .selected
            .checked_sub(1)
            .and_then(|idx| st.matches.get(idx))
            .cloned();
        (st.mode, st.root.clone().unwrap_or_default(), item)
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
            preview.set_view(lua, &PaneView::from_lines(err_lines).with_filetype(""))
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
            let mut pane = PaneView::from_lines(styled).with_filetype(ft);
            if let Some(l) = match_line {
                pane = pane.with_cursor_row(l);
            }
            preview.set_view(lua, &pane)?;
            if let Some(l) = match_line {
                preview.scroll_to_center(lua, l)?;
            }
            Ok(())
        }
    }
}

fn format_result_line(mode: FinderMode, item: &ResultItem) -> StyledLine {
    if mode == FinderMode::Grep {
        let loc = format!("{}:{}", item.rel_path, item.line.unwrap_or(1));
        let snippet = item.text.as_deref().unwrap_or("").trim();
        return StyledLine::plain(" ")
            .push_styled(loc, "Comment")
            .push_plain(format!("  {snippet}"));
    }

    if let Some(slash) = item.rel_path.rfind('/') {
        if slash > 0 {
            let (dir, name) = item.rel_path.split_at(slash + 1);
            return StyledLine::plain(" ")
                .push_styled(dir, "Comment")
                .push_plain(name);
        }
    }
    StyledLine::plain(format!(" {}", item.rel_path))
}

fn render_results(lua: &Lua) -> LuaResult<()> {
    let Some(view) = mounted_view(lua) else {
        return Ok(());
    };
    let Some(menu) = view.menu(PANE_LIST) else {
        return Ok(());
    };

    let (mode, matches, selected) = {
        let st = nvim::state_ref::<FinderState>(lua)?;
        (st.mode, st.matches.clone(), st.selected)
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

    let lines = matches
        .iter()
        .map(|item| format_result_line(mode, item))
        .collect();
    let clamped = selected.clamp(1, matches.len());
    nvim::state_mut::<FinderState>(lua)?.selected = clamped;
    menu.set_items(lua, lines, Some(clamped))?;
    render_preview(lua)
}

fn set_query_inner(lua: &Lua, query: &str) -> LuaResult<()> {
    if mounted_view(lua).is_none() {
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

    let mut st = nvim::state_mut::<FinderState>(lua)?;
    st.matches = matches;
    st.selected = 1;
    drop(st);
    render_results(lua)
}

fn move_inner(lua: &Lua, delta: isize) -> LuaResult<()> {
    let Some(view) = mounted_view(lua) else {
        return Ok(());
    };
    let Some(menu) = view.menu(PANE_LIST) else {
        return Ok(());
    };
    let len = nvim::state_ref::<FinderState>(lua)?.matches.len();
    if len == 0 {
        return Ok(());
    }

    let next = menu.move_cursor(lua, delta, len)?;
    nvim::state_mut::<FinderState>(lua)?.selected = next;
    render_preview(lua)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let view = {
        let mut st = nvim::state_mut::<FinderState>(lua)?;
        if st.closing {
            return Ok(());
        }
        st.closing = true;
        st.view.take()
    };

    let _ = nvim::api(lua)?.cmd("stopinsert");
    if let Some(v) = view {
        v.close(lua)?;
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
    if mounted_view(lua).is_some() {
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

    let view = ViewLayout::vertical(2)
        .child(
            Size::Fixed(1),
            View::input(PANE_INPUT, InputOpts::default().with_title(title)),
        )
        .child(
            Size::Fill,
            ViewLayout::horizontal(2)
                .child(
                    Size::Percent(0.45),
                    View::menu(
                        PANE_LIST,
                        MenuOpts::default().with_title("Results").focus(false),
                    ),
                )
                .child(
                    Size::Fill,
                    View::preview(PANE_PREVIEW, PreviewOpts::default().with_title("Preview")),
                ),
        )
        .mount(
            lua,
            "NvimCoreFinder",
            compute_area,
            lua.create_function(|lua, ()| close_inner(lua))?,
        )?;

    if let Some(input) = view.input(PANE_INPUT) {
        input.on_change(
            lua,
            view.augroup,
            lua.create_function(|lua, query: String| set_query_inner(lua, &query))?,
        )?;
        input.on_submit(
            lua,
            lua.create_function(|lua, _query: String| open_selected_inner(lua))?,
        )?;
        input.on_cancel(lua, lua.create_function(|lua, ()| close_inner(lua))?)?;

        for mode_key in ["i", "n"] {
            let popup = input.popup();
            popup.bind_keymap(
                lua,
                mode_key,
                "<C-c>",
                lua.create_function(|lua, ()| close_inner(lua))?,
            )?;
            popup.bind_keymap(
                lua,
                mode_key,
                "<C-n>",
                lua.create_function(|lua, ()| move_inner(lua, 1))?,
            )?;
            popup.bind_keymap(
                lua,
                mode_key,
                "<C-p>",
                lua.create_function(|lua, ()| move_inner(lua, -1))?,
            )?;
            popup.bind_keymap(
                lua,
                mode_key,
                "<Down>",
                lua.create_function(|lua, ()| move_inner(lua, 1))?,
            )?;
            popup.bind_keymap(
                lua,
                mode_key,
                "<Up>",
                lua.create_function(|lua, ()| move_inner(lua, -1))?,
            )?;
        }
    }

    {
        let mut st = nvim::state_mut::<FinderState>(lua)?;
        st.mode = mode;
        st.root = Some(root);
        st.all_files = all_files;
        st.view = Some(view);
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
                let out = lua.create_table()?;
                match res {
                    crate::PreviewContent::Binary => {
                        out.set("is_binary", true)?;
                        out.set("lines", lua.create_table()?)?;
                    }
                    crate::PreviewContent::Text(lines) => {
                        out.set("is_binary", false)?;
                        out.set("lines", lua.create_sequence_from(lines)?)?;
                    }
                }
                Ok(out)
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
