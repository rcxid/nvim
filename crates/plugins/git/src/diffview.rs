//! Independent tabpage side-by-side Diffview (`sindrets/diffview.nvim` style) for `git`.

use std::{path::PathBuf, process::Command};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;
use nvim_ui::{
    components::Toast,
    renderer::{PaneView, apply_pane_view},
};

use crate::{
    core::find_repo_root,
    panels_core::{StatusEntry, fetch_status, stage_file},
};

const FILE_LIST_WIDTH: i64 = 32;

#[derive(Default)]
struct DiffviewState {
    root: Option<PathBuf>,
    entries: Vec<StatusEntry>,
    selected_idx: usize,
    list_win: Option<i64>,
    list_buf: Option<i64>,
    list_ns: Option<i64>,
    left_win: Option<i64>,
    left_buf: Option<i64>,
    right_win: Option<i64>,
}

fn is_open_inner(lua: &Lua) -> LuaResult<bool> {
    let (lw, lb) = {
        let st = nvim::state_ref::<DiffviewState>(lua)?;
        (st.list_win, st.list_buf)
    };
    let (Some(w), Some(b)) = (lw, lb) else {
        return Ok(false);
    };
    let api = nvim::api(lua)?;
    Ok(api.win_is_valid(w)? && api.buf_is_valid(b)?)
}

fn read_head_lines(root: &PathBuf, rel_path: &str) -> Vec<String> {
    let spec = format!("HEAD:{rel_path}");
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", &spec])
        .output();
    match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn render_file_list(lua: &Lua) -> LuaResult<()> {
    let (win_opt, buf_opt, ns_opt, entries, selected_idx) = {
        let st = nvim::state_ref::<DiffviewState>(lua)?;
        (
            st.list_win,
            st.list_buf,
            st.list_ns,
            st.entries.clone(),
            st.selected_idx,
        )
    };
    let Some(buf) = buf_opt else {
        return Ok(());
    };
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf)? {
        return Ok(());
    }
    let ns = match ns_opt {
        Some(n) => n,
        None => {
            let n = api.create_namespace("nvim_core_git_diffview")?;
            nvim::state_mut::<DiffviewState>(lua)?.list_ns = Some(n);
            n
        }
    };

    let mut lines = Vec::with_capacity(entries.len() + 2);
    lines.push(StyledLine::styled(
        format!(" Diffview ({})", entries.len()),
        "Title",
    ));
    lines.push(StyledLine::styled(" <CR> diff  s stage  R  q", "Comment"));

    if entries.is_empty() {
        lines.push(StyledLine::styled("  Working tree clean", "Comment"));
    } else {
        for (idx, entry) in entries.iter().enumerate() {
            let active = idx == selected_idx;
            lines.push(
                StyledLine::empty()
                    .push_styled(
                        if active { "▸ " } else { "  " },
                        if active { "Title" } else { "Normal" },
                    )
                    .push_styled(entry.section.label(), entry.section.hl())
                    .push_plain(" ")
                    .push_styled(&entry.code, entry.section.hl())
                    .push_plain(" ")
                    .push_styled(&entry.rel_path, if active { "Title" } else { "Normal" }),
            );
        }
    }

    drop(api);
    let view = PaneView::from_lines(lines);
    let _ = nvim::api(lua)?.set_buf_option(lua, buf, "modifiable", true);
    apply_pane_view(lua, buf, win_opt, ns, &view)?;
    let _ = nvim::api(lua)?.set_buf_option(lua, buf, "modifiable", false);
    Ok(())
}

fn show_entry_diff(lua: &Lua, idx: usize) -> LuaResult<()> {
    let (root_opt, entry_opt, left_win_opt, left_buf_opt, right_win_opt, list_win_opt) = {
        let st = nvim::state_ref::<DiffviewState>(lua)?;
        (
            st.root.clone(),
            st.entries.get(idx).cloned(),
            st.left_win,
            st.left_buf,
            st.right_win,
            st.list_win,
        )
    };
    let (Some(root), Some(entry), Some(left_win), Some(left_buf), Some(right_win)) = (
        root_opt,
        entry_opt,
        left_win_opt,
        left_buf_opt,
        right_win_opt,
    ) else {
        return Ok(());
    };

    let head_lines = read_head_lines(&root, &entry.rel_path);
    let api = nvim::api(lua)?;
    if !api.win_is_valid(left_win)? || !api.win_is_valid(right_win)? {
        return Ok(());
    }

    // Populate HEAD buffer (left pane).
    let _ = api.set_buf_option(lua, left_buf, "modifiable", true);
    api.buf_set_lines(left_buf, 0, -1, false, head_lines)?;
    let _ = api.set_buf_option(lua, left_buf, "modifiable", false);
    let _ = api.set_win_option(lua, left_win, "diff", true);

    // Populate working tree file (right pane).
    let full_path = root.join(&entry.rel_path);
    let _ = api.set_current_win(right_win);
    if full_path.exists() {
        let escaped = api.fnameescape(&full_path.to_string_lossy())?;
        api.cmd(&format!("edit {escaped}"))?;
    } else {
        let empty = api.create_buf(false, true)?;
        let _ = api.win_set_buf(right_win, empty);
    }
    let _ = api.cmd("diffthis")?;

    // Sync diff on left pane as well.
    let _ = api.set_current_win(left_win);
    let _ = api.win_set_buf(left_win, left_buf);
    let _ = api.cmd("diffthis")?;

    if let Some(lw) = list_win_opt {
        if api.win_is_valid(lw)? {
            let _ = api.set_current_win(lw);
        }
    }
    nvim::state_mut::<DiffviewState>(lua)?.selected_idx = idx;
    drop(api);
    render_file_list(lua)
}

fn entry_index_at_cursor(lua: &Lua) -> Option<usize> {
    let lw = nvim::state_ref::<DiffviewState>(lua).ok()?.list_win?;
    let row = usize::try_from(nvim::api(lua).ok()?.win_get_cursor(lw).ok()?.row).ok()?;
    // Rows 1 and 2 are header + hints.
    if row <= 2 {
        return None;
    }
    let idx = row - 3;
    let len = nvim::state_ref::<DiffviewState>(lua).ok()?.entries.len();
    (idx < len).then_some(idx)
}

fn refresh_entries(lua: &Lua) -> LuaResult<()> {
    let Some(root) = nvim::state_ref::<DiffviewState>(lua)?.root.clone() else {
        return Ok(());
    };
    let entries = fetch_status(&root);
    let clamped = if entries.is_empty() {
        0
    } else {
        nvim::state_ref::<DiffviewState>(lua)?
            .selected_idx
            .min(entries.len() - 1)
    };
    {
        let mut st = nvim::state_mut::<DiffviewState>(lua)?;
        st.entries = entries;
        st.selected_idx = clamped;
    }
    render_file_list(lua)
}

fn stage_at_cursor(lua: &Lua) -> LuaResult<()> {
    let Some(idx) = entry_index_at_cursor(lua) else {
        return Ok(());
    };
    let (root_opt, entry_opt) = {
        let st = nvim::state_ref::<DiffviewState>(lua)?;
        (st.root.clone(), st.entries.get(idx).cloned())
    };
    let (Some(root), Some(entry)) = (root_opt, entry_opt) else {
        return Ok(());
    };
    if let Err(err) = stage_file(&root, &entry.rel_path) {
        return Toast::error(lua, &err);
    }
    refresh_entries(lua)
}

pub fn close(lua: &Lua) -> LuaResult<()> {
    let was_open = is_open_inner(lua)?;
    {
        let mut st = nvim::state_mut::<DiffviewState>(lua)?;
        st.list_win = None;
        st.list_buf = None;
        st.left_win = None;
        st.left_buf = None;
        st.right_win = None;
        st.entries.clear();
        st.root = None;
    }
    if was_open {
        let _ = nvim::api(lua)?.cmd("tabclose");
    }
    Ok(())
}

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    if is_open_inner(lua)? {
        return close(lua);
    }
    open(lua)
}

pub fn open(lua: &Lua) -> LuaResult<()> {
    if is_open_inner(lua)? {
        if let Some(lw) = nvim::state_ref::<DiffviewState>(lua)?.list_win {
            let _ = nvim::api(lua)?.set_current_win(lw);
        }
        return Ok(());
    }

    let cwd = nvim::api(lua)?.getcwd()?;
    let Some(root) = find_repo_root(&cwd) else {
        return Toast::warn(lua, "Not inside a Git repository");
    };
    let entries = fetch_status(&root);
    if entries.is_empty() {
        return Toast::info(lua, "Working tree clean");
    }

    let api = nvim::api(lua)?;
    api.cmd("tabnew")?;
    let left_win = api.get_current_win()?;
    let left_buf = api.create_buf(false, true)?;
    let _ = api.set_buf_option(lua, left_buf, "buftype", "nofile");
    let _ = api.set_buf_option(lua, left_buf, "bufhidden", "wipe");
    let _ = api.set_buf_option(lua, left_buf, "swapfile", false);
    let _ = api.win_set_buf(left_win, left_buf);

    api.cmd("rightbelow vsplit")?;
    let right_win = api.get_current_win()?;

    let _ = api.set_current_win(left_win);
    api.cmd(&format!("topleft {FILE_LIST_WIDTH}vnew"))?;
    let list_win = api.get_current_win()?;
    let list_buf = api.get_current_buf()?;
    let _ = api.set_buf_option(lua, list_buf, "buftype", "nofile");
    let _ = api.set_buf_option(lua, list_buf, "bufhidden", "wipe");
    let _ = api.set_buf_option(lua, list_buf, "swapfile", false);
    let _ = api.set_buf_option(lua, list_buf, "buflisted", false);
    let _ = api.set_buf_option(lua, list_buf, "filetype", "nvim_core_diffview");
    let _ = api.set_win_option(lua, list_win, "number", false);
    let _ = api.set_win_option(lua, list_win, "relativenumber", false);
    let _ = api.set_win_option(lua, list_win, "winfixwidth", true);
    let _ = api.set_win_option(lua, list_win, "signcolumn", "no");
    let _ = api.set_win_option(lua, list_win, "cursorline", true);
    let _ = api.win_set_width(list_win, FILE_LIST_WIDTH);

    let key_opts = lua.create_table_with_capacity(0, 3)?;
    key_opts.set("buffer", list_buf)?;
    key_opts.set("silent", true)?;
    key_opts.set("nowait", true)?;
    for lhs in ["<CR>", "l"] {
        api.keymap_set(
            "n",
            lhs,
            lua.create_function(|lua, ()| {
                if let Some(idx) = entry_index_at_cursor(lua) {
                    show_entry_diff(lua, idx)?;
                }
                Ok(())
            })?,
            &key_opts,
        )?;
    }
    api.keymap_set(
        "n",
        "s",
        lua.create_function(|lua, ()| stage_at_cursor(lua))?,
        &key_opts,
    )?;
    api.keymap_set(
        "n",
        "R",
        lua.create_function(|lua, ()| refresh_entries(lua))?,
        &key_opts,
    )?;
    api.keymap_set(
        "n",
        "q",
        lua.create_function(|lua, ()| close(lua))?,
        &key_opts,
    )?;

    {
        let mut st = nvim::state_mut::<DiffviewState>(lua)?;
        st.root = Some(root);
        st.entries = entries;
        st.selected_idx = 0;
        st.list_win = Some(list_win);
        st.list_buf = Some(list_buf);
        st.left_win = Some(left_win);
        st.left_buf = Some(left_buf);
        st.right_win = Some(right_win);
    }

    drop(api);
    show_entry_diff(lua, 0)
}
