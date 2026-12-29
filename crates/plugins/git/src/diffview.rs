//! Independent tabpage side-by-side Diffview (`sindrets/diffview.nvim` style) for `git`.

use std::{path::PathBuf, process::Command};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;
use nvim_ui::{
    components::{Toast, truncate_ellipsis, viewport_rect},
    renderer::{PaneView, apply_pane_view},
};

use crate::{
    core::find_repo_root,
    panels_core::{StatusEntry, StatusSection, fetch_status, stage_file},
};

const FILE_LIST_WIDTH: i64 = 34;

#[derive(Default)]
struct DiffviewState {
    root: Option<PathBuf>,
    entries: Vec<StatusEntry>,
    /// Maps 0-based rendered row index in `list_buf` to an index in `entries`.
    row_to_entry: Vec<Option<usize>>,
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

fn split_dir_file(rel_path: &str) -> (&str, &str) {
    match rel_path.rsplit_once('/') {
        Some((dir, file)) => (dir, file),
        None => ("", rel_path),
    }
}

fn section_title(section: StatusSection) -> &'static str {
    match section {
        StatusSection::Conflict => "Conflicts",
        StatusSection::Staged => "Staged",
        StatusSection::Unstaged => "Unstaged",
        StatusSection::Untracked => "Untracked",
    }
}

fn equalize_diff_panes(lua: &Lua, list_win: i64, left_win: i64, right_win: i64) -> LuaResult<()> {
    let vp = viewport_rect(lua)?;
    let api = nvim::api(lua)?;
    let _ = api.win_set_width(list_win, FILE_LIST_WIDTH);
    // Subtract list width and two vertical separator columns.
    let remaining = (vp.width - FILE_LIST_WIDTH - 2).max(20);
    let half = (remaining / 2).max(10);
    let _ = api.win_set_width(left_win, half);
    let _ = api.win_set_width(right_win, remaining - half);
    Ok(())
}

fn configure_diff_win(lua: &Lua, win: i64, winbar: &str) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let _ = api.set_win_option(lua, win, "number", true);
    let _ = api.set_win_option(lua, win, "relativenumber", false);
    let _ = api.set_win_option(lua, win, "wrap", false);
    let _ = api.set_win_option(lua, win, "foldenable", false);
    let _ = api.set_win_option(lua, win, "foldcolumn", "0");
    let _ = api.set_win_option(lua, win, "signcolumn", "no");
    let _ = api.set_win_option(lua, win, "cursorline", true);
    let _ = api.set_win_option(lua, win, "winbar", winbar);
    Ok(())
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

    let mut lines = Vec::new();
    let mut row_to_entry: Vec<Option<usize>> = Vec::new();

    if entries.is_empty() {
        lines.push(StyledLine::styled("  Working tree clean", "Comment"));
        row_to_entry.push(None);
    } else {
        for section in [
            StatusSection::Conflict,
            StatusSection::Staged,
            StatusSection::Unstaged,
            StatusSection::Untracked,
        ] {
            let group: Vec<(usize, &StatusEntry)> = entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.section == section)
                .collect();
            if group.is_empty() {
                continue;
            }
            if !lines.is_empty() {
                lines.push(StyledLine::empty());
                row_to_entry.push(None);
            }
            lines.push(StyledLine::styled(
                format!("▾ {} ({})", section_title(section), group.len()),
                "Title",
            ));
            row_to_entry.push(None);

            for (idx, entry) in group {
                let active = idx == selected_idx;
                let (dir, file) = split_dir_file(&entry.rel_path);
                let max_name = usize::try_from((FILE_LIST_WIDTH - 6).max(10)).unwrap_or(24);
                let file_disp = truncate_ellipsis(file, max_name);
                let rem = max_name.saturating_sub(file_disp.chars().count() + 1);
                let mut line = StyledLine::empty()
                    .push_styled(
                        if active { "▸ " } else { "  " },
                        if active { "Title" } else { "Normal" },
                    )
                    .push_styled(&entry.code, entry.section.hl())
                    .push_plain(" ")
                    .push_styled(file_disp, if active { "Title" } else { "Normal" });
                if !dir.is_empty() && rem >= 4 {
                    line = line
                        .push_plain(" ")
                        .push_styled(truncate_ellipsis(dir, rem), "Comment");
                }
                lines.push(line);
                row_to_entry.push(Some(idx));
            }
        }
    }

    lines.push(StyledLine::empty());
    row_to_entry.push(None);
    lines.push(StyledLine::styled(" <CR> diff  s stage  R  q", "Comment"));
    row_to_entry.push(None);

    let first_entry_row = row_to_entry
        .iter()
        .position(|slot| *slot == Some(selected_idx))
        .or_else(|| row_to_entry.iter().position(Option::is_some))
        .map(|i| i + 1);

    nvim::state_mut::<DiffviewState>(lua)?.row_to_entry = row_to_entry;
    drop(api);

    let view = PaneView::from_lines(lines);
    let _ = nvim::api(lua)?.set_buf_option(lua, buf, "modifiable", true);
    apply_pane_view(lua, buf, win_opt, ns, &view)?;
    let _ = nvim::api(lua)?.set_buf_option(lua, buf, "modifiable", false);

    if let (Some(lw), Some(row)) = (win_opt, first_entry_row) {
        let api = nvim::api(lua)?;
        if api.win_is_valid(lw)? {
            let row_i64 = i64::try_from(row).unwrap_or(1).max(1);
            let _ = api.win_set_cursor(lua, lw, row_i64, 0);
        }
    }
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

    // Populate working tree file (right pane) first so we can mirror its filetype.
    let full_path = root.join(&entry.rel_path);
    let _ = api.set_current_win(right_win);
    let right_buf = if full_path.exists() {
        let escaped = api.fnameescape(&full_path.to_string_lossy())?;
        api.cmd(&format!("edit {escaped}"))?;
        api.get_current_buf()?
    } else {
        let empty = api.create_buf(false, true)?;
        let _ = api.win_set_buf(right_win, empty);
        empty
    };
    let ft = api
        .get_buf_option_str(lua, right_buf, "filetype")
        .unwrap_or_default();
    let _ = api.cmd("diffthis")?;

    // Populate HEAD buffer (left pane) with matching filetype and readable name.
    let _ = api.set_current_win(left_win);
    let _ = api.win_set_buf(left_win, left_buf);
    let _ = api.set_buf_option(lua, left_buf, "modifiable", true);
    api.buf_set_lines(left_buf, 0, -1, false, head_lines)?;
    let _ = api.set_buf_option(lua, left_buf, "modifiable", false);
    if !ft.is_empty() {
        let _ = api.set_buf_option(lua, left_buf, "filetype", ft.as_str());
    }
    let head_label = format!("diffview://HEAD/{}", entry.rel_path);
    let _ = api.cmd(&format!(
        "silent keepalt file {}",
        api.fnameescape(&head_label)?
    ));
    let _ = api.cmd("diffthis")?;

    let (_, file_name) = split_dir_file(&entry.rel_path);
    drop(api);
    configure_diff_win(lua, left_win, &format!("%#Comment#  HEAD · {file_name}"))?;
    configure_diff_win(lua, right_win, &format!("%#Title#  Working · {file_name}"))?;

    if let Some(lw) = list_win_opt {
        equalize_diff_panes(lua, lw, left_win, right_win)?;
        let api = nvim::api(lua)?;
        if api.win_is_valid(lw)? {
            let _ = api.set_current_win(lw);
        }
    }
    nvim::state_mut::<DiffviewState>(lua)?.selected_idx = idx;
    render_file_list(lua)
}

fn entry_index_at_cursor(lua: &Lua) -> Option<usize> {
    let lw = nvim::state_ref::<DiffviewState>(lua).ok()?.list_win?;
    let row = usize::try_from(nvim::api(lua).ok()?.win_get_cursor(lw).ok()?.row).ok()?;
    let st = nvim::state_ref::<DiffviewState>(lua).ok()?;
    st.row_to_entry.get(row.checked_sub(1)?).copied().flatten()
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
        st.row_to_entry.clear();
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
    let _ = api.set_win_option(lua, list_win, "foldcolumn", "0");
    let _ = api.set_win_option(lua, list_win, "cursorline", true);
    let _ = api.set_win_option(
        lua,
        list_win,
        "winbar",
        format!("%#Title#  Diffview ({})", entries.len()),
    );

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
        st.row_to_entry.clear();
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
