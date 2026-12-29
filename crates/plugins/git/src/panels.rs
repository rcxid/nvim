//! Fixed-size paginated popups for `:NvimCoreGitStatus`, `:NvimCoreGitBranches`, and `:NvimCoreGitLog`.

use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;
use nvim_ui::{
    components::{
        Confirm, ConfirmOpts, Popup, PopupOpts, Toast,
        popup::{hide_cursor, restore_cursor},
        viewport_rect,
    },
    layout::WinRect,
    renderer::PaneView,
};

use crate::{
    blame::format_relative_age,
    core::find_repo_root,
    panels_core::{
        BranchEntry, LogEntry, PANEL_PAGE_SIZE, StatusEntry, StatusSection, checkout_branch,
        clamp_cursor, fetch_branches, fetch_commit_stat, fetch_log, fetch_status, paginate,
        restore_file, stage_file, step_selection, truncate_ellipsis, unstage_file,
    },
    ui::refresh_current,
};

const POPUP_WIDTH: i64 = 78;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn current_repo_root(lua: &Lua) -> LuaResult<Option<PathBuf>> {
    let cwd = nvim::api(lua)?.getcwd()?;
    Ok(find_repo_root(&cwd))
}

fn has_modified_buffers(lua: &Lua) -> LuaResult<bool> {
    let api = nvim::api(lua)?;
    for buf in api.list_bufs()? {
        if api.get_buf_option_bool(lua, buf, "buflisted")?
            && api.get_buf_option_str(lua, buf, "buftype")?.is_empty()
            && api.get_buf_option_bool(lua, buf, "modified")?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

struct PickerGeom {
    rect: WinRect,
    page_size: usize,
    width: usize,
}

fn compute_geom(lua: &Lua) -> LuaResult<PickerGeom> {
    let vp = viewport_rect(lua)?;
    let max_width = (vp.width - 4).max(36).min(vp.width);
    let width = POPUP_WIDTH.min(max_width);
    let max_page = (vp.height - 6).clamp(3, 100);
    // safe: `max_page` is clamped to `3..=100`.
    let page_size = PANEL_PAGE_SIZE.min(max_page as usize);
    // safe: `page_size` is at most `PANEL_PAGE_SIZE` (10).
    let height = page_size as i64 + 2;
    Ok(PickerGeom {
        rect: WinRect {
            row: ((vp.height - height) / 2).max(1),
            col: ((vp.width - width) / 2).max(0),
            width,
            height,
        },
        page_size,
        // safe: `width` is positive and clamped to viewport columns.
        width: width as usize,
    })
}

fn footer_line(width: usize, page: usize, total_pages: usize, hints: &str) -> StyledLine {
    let page_info = format!(" Page {}/{}", page + 1, total_pages);
    let gap = width
        .saturating_sub(page_info.chars().count() + hints.chars().count())
        .max(1);
    StyledLine::empty()
        .push_styled(page_info, "Special")
        .push_plain(" ".repeat(gap))
        .push_styled(hints, "Comment")
}

struct SharedClose {
    saved_cursor: Option<String>,
    closed: bool,
}

fn close_popup(lua: &Lua, popup: &Popup, st: &Rc<RefCell<SharedClose>>) -> LuaResult<()> {
    let saved = {
        let mut guard = st.borrow_mut();
        if guard.closed {
            return Ok(());
        }
        guard.closed = true;
        guard.saved_cursor.take()
    };
    restore_cursor(lua, &saved);
    popup.close(lua)
}

fn render_status_lines(
    entries: &[StatusEntry],
    page: usize,
    cursor: usize,
    page_size: usize,
    width: usize,
) -> Vec<StyledLine> {
    let range = paginate(entries.len(), page, page_size);
    let page_len = range.end.saturating_sub(range.start);
    let cur = clamp_cursor(cursor, page_len);
    let mut lines = Vec::with_capacity(page_size + 2);

    for row in 0..page_size {
        let idx = range.start + row;
        let Some(entry) = entries.get(idx).filter(|_| idx < range.end) else {
            lines.push(StyledLine::plain(""));
            continue;
        };
        let selected = row == cur;
        let path_max = width.saturating_sub(18).max(10);
        let path_display = truncate_ellipsis(&entry.rel_path, path_max);
        let line = StyledLine::empty()
            .push_styled(
                if selected { " ▸ " } else { "   " },
                if selected { "Title" } else { "Normal" },
            )
            .push_styled(entry.section.label(), entry.section.hl())
            .push_plain("  ")
            .push_styled(&entry.code, entry.section.hl())
            .push_plain("  ")
            .push_styled(path_display, if selected { "Title" } else { "Normal" });
        lines.push(line);
    }

    lines.push(StyledLine::styled("─".repeat(width), "FloatBorder"));
    lines.push(footer_line(
        width,
        range.page,
        range.total_pages,
        "j/k h/l  <CR> open  s stage  r restore  q esc ",
    ));
    lines
}

pub fn open_status(lua: &Lua) -> LuaResult<()> {
    let Some(root) = current_repo_root(lua)? else {
        return Toast::warn(lua, "Not inside a Git repository");
    };
    let entries = fetch_status(&root);
    if entries.is_empty() {
        return Toast::info(lua, "Working tree clean");
    }

    let geom = compute_geom(lua)?;
    let close_st = Rc::new(RefCell::new(SharedClose {
        saved_cursor: hide_cursor(lua).ok().flatten(),
        closed: false,
    }));
    let mut opts = PopupOpts::default()
        .with_title(format!("Git Status ({})", entries.len()))
        .focus(true)
        .cursorline(true);
    opts.namespace = "nvim_core_git_status";
    let popup = Popup::open(lua, geom.rect, opts)?;

    struct State {
        root: PathBuf,
        entries: Vec<StatusEntry>,
        page: usize,
        cursor: usize,
    }
    let st = Rc::new(RefCell::new(State {
        root,
        entries,
        page: 0,
        cursor: 0,
    }));

    fn render_status_popup(
        lua: &Lua,
        p: &Popup,
        s: &Rc<RefCell<State>>,
        page_size: usize,
        width: usize,
    ) -> LuaResult<()> {
        let g = s.borrow();
        let range = paginate(g.entries.len(), g.page, page_size);
        let page_len = range.end.saturating_sub(range.start);
        let row = if page_len == 0 {
            1
        } else {
            clamp_cursor(g.cursor, page_len) + 1
        };
        let lines = render_status_lines(&g.entries, g.page, g.cursor, page_size, width);
        p.set_view(lua, &PaneView::from_lines(lines).with_cursor_row(row))
    }

    let ps = geom.page_size;
    let width = geom.width;
    render_status_popup(lua, &popup, &st, ps, width)?;

    for (lhs, delta) in [("j", 1isize), ("<Down>", 1), ("k", -1), ("<Up>", -1)] {
        let p = popup.clone();
        let s = Rc::clone(&st);
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| {
                {
                    let mut g = s.borrow_mut();
                    let next = step_selection(g.entries.len(), g.page, g.cursor, ps, delta);
                    g.page = next.page;
                    g.cursor = next.cursor;
                }
                render_status_popup(lua, &p, &s, ps, width)
            })?,
        )?;
    }

    for (lhs, delta) in [
        ("l", 1isize),
        ("<Right>", 1),
        ("]", 1),
        ("h", -1),
        ("<Left>", -1),
        ("[", -1),
    ] {
        let p = popup.clone();
        let s = Rc::clone(&st);
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| {
                {
                    let mut g = s.borrow_mut();
                    let range = paginate(g.entries.len(), g.page, ps);
                    if range.total_pages > 1 {
                        g.page = if delta >= 0 {
                            range.page.saturating_add(1).min(range.total_pages - 1)
                        } else {
                            range.page.saturating_sub(1)
                        };
                    }
                }
                render_status_popup(lua, &p, &s, ps, width)
            })?,
        )?;
    }

    // <CR> open selected file
    {
        let p = popup.clone();
        let s = Rc::clone(&st);
        let c = Rc::clone(&close_st);
        popup.bind_keymap(
            lua,
            "n",
            "<CR>",
            lua.create_function(move |lua, ()| {
                let target = {
                    let g = s.borrow();
                    let range = paginate(g.entries.len(), g.page, ps);
                    let cur = clamp_cursor(g.cursor, range.end.saturating_sub(range.start));
                    g.entries
                        .get(range.start + cur)
                        .map(|e| g.root.join(&e.rel_path))
                };
                close_popup(lua, &p, &c)?;
                if let Some(path) = target {
                    let api = nvim::api(lua)?;
                    let escaped = api.fnameescape(&path.to_string_lossy())?;
                    api.cmd(&format!("edit {escaped}"))?;
                }
                Ok(())
            })?,
        )?;
    }

    // `s` toggle stage / unstage
    {
        let p = popup.clone();
        let s = Rc::clone(&st);
        let c = Rc::clone(&close_st);
        popup.bind_keymap(
            lua,
            "n",
            "s",
            lua.create_function(move |lua, ()| {
                let (root, entry) = {
                    let g = s.borrow();
                    let range = paginate(g.entries.len(), g.page, ps);
                    let cur = clamp_cursor(g.cursor, range.end.saturating_sub(range.start));
                    (g.root.clone(), g.entries.get(range.start + cur).cloned())
                };
                let Some(entry) = entry else {
                    return Ok(());
                };
                let res = if entry.section == StatusSection::Staged {
                    unstage_file(&root, &entry.rel_path)
                } else {
                    stage_file(&root, &entry.rel_path)
                };
                if let Err(err) = res {
                    return Toast::error(lua, &err);
                }
                let updated = fetch_status(&root);
                if updated.is_empty() {
                    close_popup(lua, &p, &c)?;
                    return Toast::info(lua, "Working tree clean");
                }
                {
                    let mut g = s.borrow_mut();
                    g.entries = updated;
                    let range = paginate(g.entries.len(), g.page, ps);
                    g.page = range.page;
                    g.cursor = clamp_cursor(g.cursor, range.end.saturating_sub(range.start));
                }
                render_status_popup(lua, &p, &s, ps, width)?;
                let _ = refresh_current(lua);
                Ok(())
            })?,
        )?;
    }

    // `r` restore file (with Confirm dialog)
    {
        let p = popup.clone();
        let s = Rc::clone(&st);
        let c = Rc::clone(&close_st);
        popup.bind_keymap(
            lua,
            "n",
            "r",
            lua.create_function(move |lua, ()| {
                let (root, entry) = {
                    let g = s.borrow();
                    let range = paginate(g.entries.len(), g.page, ps);
                    let cur = clamp_cursor(g.cursor, range.end.saturating_sub(range.start));
                    (g.root.clone(), g.entries.get(range.start + cur).cloned())
                };
                let Some(entry) = entry else {
                    return Ok(());
                };
                if entry.section == StatusSection::Untracked {
                    return Toast::warn(lua, "Untracked file cannot be restored via git restore");
                }
                let rel = entry.rel_path.clone();
                let r_cb = root.clone();
                let p_cb = p.clone();
                let s_cb = Rc::clone(&s);
                let c_cb = Rc::clone(&c);
                let on_confirm = lua.create_function(move |lua, accepted: bool| {
                    if !accepted {
                        return Ok(());
                    }
                    if let Err(err) = restore_file(&r_cb, &rel) {
                        return Toast::error(lua, &err);
                    }
                    let updated = fetch_status(&r_cb);
                    if updated.is_empty() {
                        close_popup(lua, &p_cb, &c_cb)?;
                        return Toast::info(lua, "Working tree clean");
                    }
                    {
                        let mut g = s_cb.borrow_mut();
                        g.entries = updated;
                        let range = paginate(g.entries.len(), g.page, ps);
                        g.page = range.page;
                        g.cursor = clamp_cursor(g.cursor, range.end.saturating_sub(range.start));
                    }
                    render_status_popup(lua, &p_cb, &s_cb, ps, width)?;
                    let _ = refresh_current(lua);
                    Toast::success(lua, &format!("Restored {rel}"))
                })?;
                let _ = Confirm::open(
                    lua,
                    ConfirmOpts::default()
                        .with_title("Git Restore")
                        .with_message(format!("Discard changes in {}?", entry.rel_path)),
                    on_confirm,
                )?;
                Ok(())
            })?,
        )?;
    }

    for lhs in ["q", "<Esc>"] {
        let p = popup.clone();
        let c = Rc::clone(&close_st);
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| close_popup(lua, &p, &c))?,
        )?;
    }

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreGitStatus", true)?;
    let leave = lua.create_table_with_capacity(0, 4)?;
    leave.set("group", group)?;
    leave.set("buffer", popup.buf)?;
    leave.set("once", true)?;
    let p_l = popup;
    let c_l = close_st;
    leave.set(
        "callback",
        lua.create_function(move |lua, ()| close_popup(lua, &p_l, &c_l))?,
    )?;
    api.create_autocmd("BufLeave", &leave)?;
    Ok(())
}

fn render_branch_lines(
    entries: &[BranchEntry],
    page: usize,
    cursor: usize,
    page_size: usize,
    width: usize,
) -> Vec<StyledLine> {
    let range = paginate(entries.len(), page, page_size);
    let page_len = range.end.saturating_sub(range.start);
    let cur = clamp_cursor(cursor, page_len);
    let mut lines = Vec::with_capacity(page_size + 2);

    for row in 0..page_size {
        let idx = range.start + row;
        let Some(entry) = entries.get(idx).filter(|_| idx < range.end) else {
            lines.push(StyledLine::plain(""));
            continue;
        };
        let selected = row == cur;
        let name = truncate_ellipsis(&entry.name, width.saturating_sub(8).max(12));
        let line = StyledLine::empty()
            .push_styled(
                if selected { " ▸ " } else { "   " },
                if selected { "Title" } else { "Normal" },
            )
            .push_styled(if entry.is_current { "● " } else { "  " }, "DiagnosticOk")
            .push_styled(
                name,
                if selected || entry.is_current {
                    "Title"
                } else {
                    "Normal"
                },
            );
        lines.push(line);
    }

    lines.push(StyledLine::styled("─".repeat(width), "FloatBorder"));
    lines.push(footer_line(
        width,
        range.page,
        range.total_pages,
        "j/k h/l  <CR> switch  q esc ",
    ));
    lines
}

pub fn open_branches(lua: &Lua) -> LuaResult<()> {
    let Some(root) = current_repo_root(lua)? else {
        return Toast::warn(lua, "Not inside a Git repository");
    };
    let entries = fetch_branches(&root);
    if entries.is_empty() {
        return Toast::info(lua, "No local branches found");
    }

    let geom = compute_geom(lua)?;
    let close_st = Rc::new(RefCell::new(SharedClose {
        saved_cursor: hide_cursor(lua).ok().flatten(),
        closed: false,
    }));
    let mut opts = PopupOpts::default()
        .with_title(format!("Git Branches ({})", entries.len()))
        .focus(true)
        .cursorline(true);
    opts.namespace = "nvim_core_git_branches";
    let popup = Popup::open(lua, geom.rect, opts)?;
    let page = Rc::new(RefCell::new(0usize));
    let cursor = Rc::new(RefCell::new(0usize));
    let entries = Rc::new(entries);

    let render = |lua: &Lua, p: &Popup| -> LuaResult<()> {
        let range = paginate(entries.len(), *page.borrow(), geom.page_size);
        let row = clamp_cursor(*cursor.borrow(), range.end.saturating_sub(range.start)) + 1;
        let lines = render_branch_lines(
            &entries,
            *page.borrow(),
            *cursor.borrow(),
            geom.page_size,
            geom.width,
        );
        p.set_view(lua, &PaneView::from_lines(lines).with_cursor_row(row))
    };

    render(lua, &popup)?;

    for (lhs, delta) in [("j", 1isize), ("<Down>", 1), ("k", -1), ("<Up>", -1)] {
        let p = popup.clone();
        let e = Rc::clone(&entries);
        let pg = Rc::clone(&page);
        let cr = Rc::clone(&cursor);
        let ps = geom.page_size;
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| {
                let next = step_selection(e.len(), *pg.borrow(), *cr.borrow(), ps, delta);
                *pg.borrow_mut() = next.page;
                *cr.borrow_mut() = next.cursor;
                let range = paginate(e.len(), next.page, ps);
                let row = clamp_cursor(next.cursor, range.end.saturating_sub(range.start)) + 1;
                let lines = render_branch_lines(&e, next.page, next.cursor, ps, geom.width);
                p.set_view(lua, &PaneView::from_lines(lines).with_cursor_row(row))
            })?,
        )?;
    }

    {
        let p = popup.clone();
        let e = Rc::clone(&entries);
        let pg = Rc::clone(&page);
        let cr = Rc::clone(&cursor);
        let c = Rc::clone(&close_st);
        let ps = geom.page_size;
        popup.bind_keymap(
            lua,
            "n",
            "<CR>",
            lua.create_function(move |lua, ()| {
                let range = paginate(e.len(), *pg.borrow(), ps);
                let cur = clamp_cursor(*cr.borrow(), range.end.saturating_sub(range.start));
                let target = e.get(range.start + cur).cloned();
                close_popup(lua, &p, &c)?;
                let Some(branch) = target else {
                    return Ok(());
                };
                if branch.is_current {
                    return Toast::info(lua, &format!("Already on {}", branch.name));
                }
                if has_modified_buffers(lua)? {
                    return Toast::warn(lua, "Unsaved buffers exist; save before switching branch");
                }
                match checkout_branch(&root, &branch.name) {
                    Ok(()) => {
                        let api = nvim::api(lua)?;
                        let _ = api.cmd("silent! checktime");
                        let _ = api.cmd("silent! redrawstatus");
                        drop(api);
                        let _ = refresh_current(lua);
                        Toast::success(lua, &format!("Switched branch -> {}", branch.name))
                    }
                    Err(err) => Toast::error(lua, &err),
                }
            })?,
        )?;
    }

    for lhs in ["q", "<Esc>"] {
        let p = popup.clone();
        let c = Rc::clone(&close_st);
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| close_popup(lua, &p, &c))?,
        )?;
    }

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreGitBranches", true)?;
    let leave = lua.create_table_with_capacity(0, 4)?;
    leave.set("group", group)?;
    leave.set("buffer", popup.buf)?;
    leave.set("once", true)?;
    let p_l = popup;
    let c_l = close_st;
    leave.set(
        "callback",
        lua.create_function(move |lua, ()| close_popup(lua, &p_l, &c_l))?,
    )?;
    api.create_autocmd("BufLeave", &leave)?;
    Ok(())
}

fn render_log_lines(
    entries: &[LogEntry],
    page: usize,
    cursor: usize,
    page_size: usize,
    width: usize,
    now: u64,
) -> Vec<StyledLine> {
    let range = paginate(entries.len(), page, page_size);
    let page_len = range.end.saturating_sub(range.start);
    let cur = clamp_cursor(cursor, page_len);
    let mut lines = Vec::with_capacity(page_size + 2);

    for row in 0..page_size {
        let idx = range.start + row;
        let Some(entry) = entries.get(idx).filter(|_| idx < range.end) else {
            lines.push(StyledLine::plain(""));
            continue;
        };
        let selected = row == cur;
        let age = format_relative_age(entry.time, now);
        let author = truncate_ellipsis(&entry.author, 10);
        let fixed = 3 + 8 + 1 + 11 + age.chars().count() + 3;
        let sum_max = width.saturating_sub(fixed).max(10);
        let summary = truncate_ellipsis(&entry.summary, sum_max);
        let line = StyledLine::empty()
            .push_styled(
                if selected { " ▸ " } else { "   " },
                if selected { "Title" } else { "Normal" },
            )
            .push_styled(&entry.sha, "Special")
            .push_plain("  ")
            .push_styled(format!("{author:<10}"), "Comment")
            .push_plain(" ")
            .push_styled(summary, if selected { "Title" } else { "Normal" })
            .push_plain("  ")
            .push_styled(age, "Comment");
        lines.push(line);
    }

    lines.push(StyledLine::styled("─".repeat(width), "FloatBorder"));
    lines.push(footer_line(
        width,
        range.page,
        range.total_pages,
        "j/k h/l  <CR> show  q esc ",
    ));
    lines
}

fn open_commit_detail(lua: &Lua, root: PathBuf, sha: &str) -> LuaResult<()> {
    let body = match fetch_commit_stat(root.as_path(), sha) {
        Ok(text) => text,
        Err(err) => return Toast::error(lua, &err),
    };
    let lines: Vec<StyledLine> = body
        .lines()
        .map(|l| {
            if l.starts_with("commit ") {
                StyledLine::styled(l, "Special")
            } else if l.starts_with("Author:") || l.starts_with("Date:") {
                StyledLine::styled(l, "Comment")
            } else {
                StyledLine::plain(l)
            }
        })
        .collect();
    let vp = viewport_rect(lua)?;
    let width = 82.min((vp.width - 4).max(40));
    let height = i64::try_from(lines.len())
        .unwrap_or(10)
        .clamp(6, (vp.height - 6).max(6));
    let rect = WinRect {
        row: ((vp.height - height) / 2).max(1),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    };
    let mut opts = PopupOpts::default()
        .with_title(format!("Commit {sha}"))
        .focus(true);
    opts.namespace = "nvim_core_git_commit";
    let popup = Popup::open(lua, rect, opts)?;
    popup.set_view(lua, &PaneView::from_lines(lines))?;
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
}

pub fn open_log(lua: &Lua) -> LuaResult<()> {
    let Some(root) = current_repo_root(lua)? else {
        return Toast::warn(lua, "Not inside a Git repository");
    };
    let entries = fetch_log(&root, 100);
    if entries.is_empty() {
        return Toast::info(lua, "No commits found");
    }

    let geom = compute_geom(lua)?;
    let now = now_secs();
    let close_st = Rc::new(RefCell::new(SharedClose {
        saved_cursor: hide_cursor(lua).ok().flatten(),
        closed: false,
    }));
    let mut opts = PopupOpts::default()
        .with_title(format!("Git Log ({})", entries.len()))
        .focus(true)
        .cursorline(true);
    opts.namespace = "nvim_core_git_log";
    let popup = Popup::open(lua, geom.rect, opts)?;
    let page = Rc::new(RefCell::new(0usize));
    let cursor = Rc::new(RefCell::new(0usize));
    let entries = Rc::new(entries);

    let init_lines = render_log_lines(&entries, 0, 0, geom.page_size, geom.width, now);
    popup.set_view(lua, &PaneView::from_lines(init_lines).with_cursor_row(1))?;

    for (lhs, delta) in [("j", 1isize), ("<Down>", 1), ("k", -1), ("<Up>", -1)] {
        let p = popup.clone();
        let e = Rc::clone(&entries);
        let pg = Rc::clone(&page);
        let cr = Rc::clone(&cursor);
        let ps = geom.page_size;
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| {
                let next = step_selection(e.len(), *pg.borrow(), *cr.borrow(), ps, delta);
                *pg.borrow_mut() = next.page;
                *cr.borrow_mut() = next.cursor;
                let range = paginate(e.len(), next.page, ps);
                let row = clamp_cursor(next.cursor, range.end.saturating_sub(range.start)) + 1;
                let lines = render_log_lines(&e, next.page, next.cursor, ps, geom.width, now);
                p.set_view(lua, &PaneView::from_lines(lines).with_cursor_row(row))
            })?,
        )?;
    }

    for (lhs, delta) in [
        ("l", 1isize),
        ("<Right>", 1),
        ("]", 1),
        ("h", -1),
        ("<Left>", -1),
        ("[", -1),
    ] {
        let p = popup.clone();
        let e = Rc::clone(&entries);
        let pg = Rc::clone(&page);
        let cr = Rc::clone(&cursor);
        let ps = geom.page_size;
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| {
                let range = paginate(e.len(), *pg.borrow(), ps);
                if range.total_pages > 1 {
                    let next_p = if delta >= 0 {
                        range.page.saturating_add(1).min(range.total_pages - 1)
                    } else {
                        range.page.saturating_sub(1)
                    };
                    *pg.borrow_mut() = next_p;
                    let next_r = paginate(e.len(), next_p, ps);
                    let cur = clamp_cursor(*cr.borrow(), next_r.end.saturating_sub(next_r.start));
                    *cr.borrow_mut() = cur;
                    let lines = render_log_lines(&e, next_p, cur, ps, geom.width, now);
                    p.set_view(lua, &PaneView::from_lines(lines).with_cursor_row(cur + 1))?;
                }
                Ok(())
            })?,
        )?;
    }

    {
        let p = popup.clone();
        let e = Rc::clone(&entries);
        let pg = Rc::clone(&page);
        let cr = Rc::clone(&cursor);
        let c = Rc::clone(&close_st);
        let ps = geom.page_size;
        popup.bind_keymap(
            lua,
            "n",
            "<CR>",
            lua.create_function(move |lua, ()| {
                let range = paginate(e.len(), *pg.borrow(), ps);
                let cur = clamp_cursor(*cr.borrow(), range.end.saturating_sub(range.start));
                let target = e.get(range.start + cur).map(|it| it.sha.clone());
                close_popup(lua, &p, &c)?;
                if let Some(sha) = target {
                    open_commit_detail(lua, root.clone(), &sha)?;
                }
                Ok(())
            })?,
        )?;
    }

    for lhs in ["q", "<Esc>"] {
        let p = popup.clone();
        let c = Rc::clone(&close_st);
        popup.bind_keymap(
            lua,
            "n",
            lhs,
            lua.create_function(move |lua, ()| close_popup(lua, &p, &c))?,
        )?;
    }

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreGitLog", true)?;
    let leave = lua.create_table_with_capacity(0, 4)?;
    leave.set("group", group)?;
    leave.set("buffer", popup.buf)?;
    leave.set("once", true)?;
    let p_l = popup;
    let c_l = close_st;
    leave.set(
        "callback",
        lua.create_function(move |lua, ()| close_popup(lua, &p_l, &c_l))?,
    )?;
    api.create_autocmd("BufLeave", &leave)?;
    Ok(())
}
