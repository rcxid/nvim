//! Fixed-size paginated popups for `:NvimCoreGitStatus`, `:NvimCoreGitBranches`, and `:NvimCoreGitLog`
//! built on the shared [`PagedList`] component.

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
        Confirm, ConfirmOpts, PagedList, PagedListOpts, Popup, PopupOpts, Toast, truncate_ellipsis,
        viewport_rect,
    },
    layout::WinRect,
    renderer::PaneView,
};

use crate::{
    blame::format_relative_age,
    core::find_repo_root,
    panels_core::{
        StatusSection, checkout_branch, fetch_branches, fetch_commit_stat, fetch_log, fetch_status,
        restore_file, stage_file, unstage_file,
    },
    ui::refresh_current,
};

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

pub fn open_status(lua: &Lua) -> LuaResult<()> {
    let Some(root) = current_repo_root(lua)? else {
        return Toast::warn(lua, "Not inside a Git repository");
    };
    let initial = fetch_status(&root);
    if initial.is_empty() {
        return Toast::info(lua, "Working tree clean");
    }

    let total = initial.len();
    let entries = Rc::new(RefCell::new(initial));
    let entries_render = Rc::clone(&entries);
    let list = PagedList::open(
        lua,
        PagedListOpts::default()
            .with_title(format!("Git Status ({total})"))
            .with_hints("j/k h/l  <CR> open  s stage  r restore  q esc ")
            .with_namespace("nvim_core_git_status"),
        total,
        move |idx, selected, width| {
            let guard = entries_render.borrow();
            let Some(entry) = guard.get(idx) else {
                return StyledLine::plain("");
            };
            let path_max = width.saturating_sub(18).max(10);
            let path_display = truncate_ellipsis(&entry.rel_path, path_max);
            StyledLine::empty()
                .push_styled(
                    if selected { " ▸ " } else { "   " },
                    if selected { "Title" } else { "Normal" },
                )
                .push_styled(entry.section.label(), entry.section.hl())
                .push_plain("  ")
                .push_styled(&entry.code, entry.section.hl())
                .push_plain("  ")
                .push_styled(path_display, if selected { "Title" } else { "Normal" })
        },
    )?;

    // `<CR>` open file
    {
        let l = list.clone();
        let e = Rc::clone(&entries);
        let r = root.clone();
        list.bind_action(
            lua,
            "<CR>",
            lua.create_function(move |lua, ()| {
                let target = l
                    .selected_index()
                    .and_then(|i| e.borrow().get(i).map(|it| r.join(&it.rel_path)));
                l.close(lua)?;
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
        let l = list.clone();
        let e = Rc::clone(&entries);
        let r = root.clone();
        list.bind_action(
            lua,
            "s",
            lua.create_function(move |lua, ()| {
                let entry = l.selected_index().and_then(|i| e.borrow().get(i).cloned());
                let Some(entry) = entry else {
                    return Ok(());
                };
                let res = if entry.section == StatusSection::Staged {
                    unstage_file(&r, &entry.rel_path)
                } else {
                    stage_file(&r, &entry.rel_path)
                };
                if let Err(err) = res {
                    return Toast::error(lua, &err);
                }
                let updated = fetch_status(&r);
                let new_len = updated.len();
                *e.borrow_mut() = updated;
                if new_len == 0 {
                    l.close(lua)?;
                    return Toast::info(lua, "Working tree clean");
                }
                l.set_total(lua, new_len)?;
                let _ = refresh_current(lua);
                Ok(())
            })?,
        )?;
    }

    // `r` restore file (with Confirm dialog)
    {
        let l = list.clone();
        let e = Rc::clone(&entries);
        list.bind_action(
            lua,
            "r",
            lua.create_function(move |lua, ()| {
                let entry = l.selected_index().and_then(|i| e.borrow().get(i).cloned());
                let Some(entry) = entry else {
                    return Ok(());
                };
                if entry.section == StatusSection::Untracked {
                    return Toast::warn(lua, "Untracked file cannot be restored via git restore");
                }
                let rel = entry.rel_path.clone();
                let r_cb = root.clone();
                let l_cb = l.clone();
                let e_cb = Rc::clone(&e);
                let on_confirm = lua.create_function(move |lua, accepted: bool| {
                    if !accepted {
                        return Ok(());
                    }
                    if let Err(err) = restore_file(&r_cb, &rel) {
                        return Toast::error(lua, &err);
                    }
                    let updated = fetch_status(&r_cb);
                    let new_len = updated.len();
                    *e_cb.borrow_mut() = updated;
                    if new_len == 0 {
                        l_cb.close(lua)?;
                        return Toast::info(lua, "Working tree clean");
                    }
                    l_cb.set_total(lua, new_len)?;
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

    Ok(())
}

pub fn open_branches(lua: &Lua) -> LuaResult<()> {
    let Some(root) = current_repo_root(lua)? else {
        return Toast::warn(lua, "Not inside a Git repository");
    };
    let entries = Rc::new(fetch_branches(&root));
    if entries.is_empty() {
        return Toast::info(lua, "No local branches found");
    }
    let init_idx = entries.iter().position(|b| b.is_current).unwrap_or(0);
    let e_render = Rc::clone(&entries);

    let list = PagedList::open(
        lua,
        PagedListOpts::default()
            .with_title(format!("Git Branches ({})", entries.len()))
            .with_hints("j/k h/l  <CR> switch  q esc ")
            .with_initial_index(init_idx)
            .with_namespace("nvim_core_git_branches"),
        entries.len(),
        move |idx, selected, width| {
            let Some(entry) = e_render.get(idx) else {
                return StyledLine::plain("");
            };
            let name = truncate_ellipsis(&entry.name, width.saturating_sub(8).max(12));
            StyledLine::empty()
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
                )
        },
    )?;

    let l = list.clone();
    list.bind_action(
        lua,
        "<CR>",
        lua.create_function(move |lua, ()| {
            let target = l.selected_index().and_then(|i| entries.get(i).cloned());
            l.close(lua)?;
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
    Ok(())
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
    let entries = Rc::new(fetch_log(&root, 100));
    if entries.is_empty() {
        return Toast::info(lua, "No commits found");
    }
    let now = now_secs();
    let e_render = Rc::clone(&entries);

    let list = PagedList::open(
        lua,
        PagedListOpts::default()
            .with_title(format!("Git Log ({})", entries.len()))
            .with_hints("j/k h/l  <CR> show  q esc ")
            .with_namespace("nvim_core_git_log"),
        entries.len(),
        move |idx, selected, width| {
            let Some(entry) = e_render.get(idx) else {
                return StyledLine::plain("");
            };
            let age = format_relative_age(entry.time, now);
            let author = truncate_ellipsis(&entry.author, 10);
            let fixed = 3 + 8 + 1 + 11 + age.chars().count() + 3;
            let sum_max = width.saturating_sub(fixed).max(10);
            let summary = truncate_ellipsis(&entry.summary, sum_max);
            StyledLine::empty()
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
                .push_styled(age, "Comment")
        },
    )?;

    let l = list.clone();
    list.bind_action(
        lua,
        "<CR>",
        lua.create_function(move |lua, ()| {
            let target = l
                .selected_index()
                .and_then(|i| entries.get(i).map(|it| it.sha.clone()));
            l.close(lua)?;
            if let Some(sha) = target {
                open_commit_detail(lua, root.clone(), &sha)?;
            }
            Ok(())
        })?,
    )?;
    Ok(())
}
