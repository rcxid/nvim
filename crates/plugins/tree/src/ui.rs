//! Left-side project file tree sidebar implemented in Rust via `crate::nvim::NvimApi`.

use std::{collections::HashSet, path::Path};

use anyhow::Context;
use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{
    nvim,
    panel::{self, PanelEntry, PanelSlot},
    plugin::Plugin,
};
use nvim_ui::{
    components::{
        Confirm, ConfirmOpts, Input, InputOpts, Toast,
        popup::{hide_cursor, restore_cursor},
    },
    renderer::{PaneView, apply_pane_view},
};

use crate::TreePlugin;

struct Clipboard {
    path: String,
    cut: bool,
}

struct CurrentNode {
    win: i64,
    path: String,
    is_dir: bool,
    expanded: bool,
    is_root: bool,
}

struct TreeNodeEntry {
    path: String,
    is_dir: bool,
    expanded: bool,
    is_root: bool,
}

struct TreeState {
    win: Option<i64>,
    buf: Option<i64>,
    ns: Option<i64>,
    root: Option<String>,
    root_expanded: bool,
    expanded: HashSet<String>,
    nodes: Vec<TreeNodeEntry>,
    clipboard: Option<Clipboard>,
    show_hidden_override: Option<bool>,
    saved_guicursor: Option<Option<String>>,
    started_with_stdin: bool,
    setup_done: bool,
}

impl Default for TreeState {
    fn default() -> Self {
        Self {
            win: None,
            buf: None,
            ns: None,
            root: None,
            root_expanded: true,
            expanded: HashSet::new(),
            nodes: Vec::new(),
            clipboard: None,
            show_hidden_override: None,
            saved_guicursor: None,
            started_with_stdin: false,
            setup_done: false,
        }
    }
}

fn sync_tree_cursor(lua: &Lua) -> LuaResult<()> {
    let tree_buf = nvim::state_ref::<TreeState>(lua)?.buf;
    let cur_buf = nvim::api(lua)?.get_current_buf().ok();
    let in_tree = tree_buf.is_some() && cur_buf == tree_buf;

    if in_tree {
        let already_hidden = nvim::state_ref::<TreeState>(lua)?.saved_guicursor.is_some();
        if !already_hidden {
            let prev = hide_cursor(lua)?;
            nvim::state_mut::<TreeState>(lua)?.saved_guicursor = Some(prev);
        }
    } else {
        let saved = nvim::state_mut::<TreeState>(lua)?.saved_guicursor.take();
        if let Some(prev) = saved {
            restore_cursor(lua, &prev);
        }
    }
    Ok(())
}

fn effective_show_hidden(lua: &Lua, override_val: Option<bool>) -> bool {
    if let Some(v) = override_val {
        return v;
    }
    TreePlugin::settings(lua).get(crate::keys::SHOW_HIDDEN)
}

fn effective_width(lua: &Lua) -> i64 {
    let n = TreePlugin::settings(lua).get(crate::keys::WIDTH);
    if n >= 18 { n.min(80) } else { 30 }
}

fn git_hl_group(status: &str) -> Option<&'static str> {
    match status {
        "M" => Some("DiagnosticWarn"),
        "A" | "?" => Some("DiagnosticOk"),
        "D" | "U" => Some("DiagnosticError"),
        _ => None,
    }
}

fn is_open_inner(lua: &Lua) -> LuaResult<bool> {
    let (win, buf) = {
        let st = nvim::state_ref::<TreeState>(lua)?;
        (st.win, st.buf)
    };
    let (Some(w), Some(b)) = (win, buf) else {
        return Ok(false);
    };
    let api = nvim::api(lua)?;
    Ok(api.win_is_valid(w)? && api.buf_is_valid(b)?)
}

fn root_name_inner(lua: &Lua) -> LuaResult<String> {
    let stored_root = {
        let st = nvim::state_ref::<TreeState>(lua)?;
        st.root.clone()
    };
    let api = nvim::api(lua)?;
    let root = match stored_root {
        Some(r) => r,
        None => api.getcwd()?,
    };
    let tail = api.fnamemodify(&root, ":t")?;
    if tail.is_empty() { Ok(root) } else { Ok(tail) }
}

fn define_indent_hl(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let nm_opts = lua.create_table_with_capacity(0, 2)?;
    nm_opts.set("name", "Normal")?;
    nm_opts.set("link", false)?;
    let nm_hl = api.get_hl(0, &nm_opts)?;

    let indent_spec = lua.create_table_with_capacity(0, 1)?;
    indent_spec.set("fg", "#3b4048")?;
    let _ = api.set_hl(0, "NvimCoreTreeIndentGuide", &indent_spec);

    let text_spec = lua.create_table_with_capacity(0, 2)?;
    if let Ok(bg) = nm_hl.get::<i64>("bg") {
        text_spec.set("bg", bg)?;
    }
    text_spec.set("fg", "#adb4be")?;
    let _ = api.set_hl(0, "NvimCoreTreeText", &text_spec);

    let icon_spec = lua.create_table_with_capacity(0, 2)?;
    if let Ok(bg) = nm_hl.get::<i64>("bg") {
        icon_spec.set("bg", bg)?;
    }
    icon_spec.set("fg", "#7c8491")?;
    let _ = api.set_hl(0, "NvimCoreTreeIcon", &icon_spec);
    Ok(())
}

fn refresh_inner(lua: &Lua) -> LuaResult<()> {
    if !is_open_inner(lua)? {
        return Ok(());
    }
    define_indent_hl(lua)?;

    let (win, buf, ns_opt, stored_root, root_expanded, expanded_dirs, show_hidden_override) = {
        let st = nvim::state_ref::<TreeState>(lua)?;
        (
            st.win
                .context("tree window is not open")
                .map_err(nvim::to_lua_err)?,
            st.buf
                .context("tree buffer is not open")
                .map_err(nvim::to_lua_err)?,
            st.ns,
            st.root.clone(),
            st.root_expanded,
            st.expanded.iter().cloned().collect::<Vec<_>>(),
            st.show_hidden_override,
        )
    };

    let (root, root_label, prev_line, ns) = {
        let api = nvim::api(lua)?;
        let root = match stored_root {
            Some(r) => r,
            None => api.getcwd()?,
        };
        let tail = api.fnamemodify(&root, ":t")?;
        let label = if tail.is_empty() { root.clone() } else { tail };
        let prev_line = api.win_get_cursor(win)?.row;
        let ns = match ns_opt {
            Some(n) => n,
            None => api.create_namespace("nvim_core_tree")?,
        };
        (root, label, prev_line, ns)
    };

    let show_hidden = effective_show_hidden(lua, show_hidden_override);
    let include_git = TreePlugin::settings(lua).get(crate::keys::GIT_STATUS);
    let raw_nodes = crate::build_tree(&root, &expanded_dirs, show_hidden);
    let git_map = include_git.then(|| nvim_git::repo_status(&root));

    let mut lines: Vec<StyledLine> = Vec::new();
    let mut entries: Vec<TreeNodeEntry> = Vec::new();

    let root_prefix = if root_expanded { "  " } else { "  " };
    let root_hl = git_map
        .as_ref()
        .and_then(|map| map.get(&root.replace('\\', "/")))
        .and_then(|status| git_hl_group(status.as_str()));
    lines.push(match root_hl {
        Some(hl) => StyledLine::styled(root_prefix, "NvimCoreTreeIcon").push_styled(root_label, hl),
        None => StyledLine::styled(root_prefix, "NvimCoreTreeIcon")
            .push_styled(root_label, "NvimCoreTreeText"),
    });
    entries.push(TreeNodeEntry {
        path: root.clone(),
        is_dir: true,
        expanded: root_expanded,
        is_root: true,
    });

    if root_expanded {
        for node in raw_nodes {
            let indent = format!(" {}", "│ ".repeat(node.depth + 1));
            let prefix = if node.is_dir {
                if node.expanded {
                    " ".to_string()
                } else {
                    " ".to_string()
                }
            } else {
                format!("{} ", crate::core::file_icon(&node.name))
            };
            let hl = git_map
                .as_ref()
                .and_then(|map| map.get(&node.path.replace('\\', "/")))
                .and_then(|status| git_hl_group(status.as_str()));

            let styled_line = match hl {
                Some(group) => StyledLine::styled(indent, "NvimCoreTreeIndentGuide")
                    .push_styled(prefix, "NvimCoreTreeIcon")
                    .push_styled(node.name, group),
                None => StyledLine::styled(indent, "NvimCoreTreeIndentGuide")
                    .push_styled(prefix, "NvimCoreTreeIcon")
                    .push_styled(node.name, "NvimCoreTreeText"),
            };
            lines.push(styled_line);
            entries.push(TreeNodeEntry {
                path: node.path,
                is_dir: node.is_dir,
                expanded: node.expanded,
                is_root: false,
            });
        }
    }

    let target_line = usize::try_from(prev_line).unwrap_or(1);
    let view = PaneView::from_lines(lines).with_cursor_row(target_line);
    apply_pane_view(lua, buf, Some(win), ns, &view)?;

    let mut st = nvim::state_mut::<TreeState>(lua)?;
    st.root = Some(root);
    st.ns = Some(ns);
    st.nodes = entries;
    Ok(())
}

fn current_node(lua: &Lua) -> LuaResult<Option<CurrentNode>> {
    if !is_open_inner(lua)? {
        return Ok(None);
    }
    let win = nvim::state_ref::<TreeState>(lua)?
        .win
        .context("tree window is not open")
        .map_err(nvim::to_lua_err)?;
    let line = nvim::api(lua)?.win_get_cursor(win)?.row;
    let st = nvim::state_ref::<TreeState>(lua)?;
    let Some(idx) = usize::try_from(line - 1).ok() else {
        return Ok(None);
    };
    let Some(entry) = st.nodes.get(idx) else {
        return Ok(None);
    };
    Ok(Some(CurrentNode {
        win,
        path: entry.path.clone(),
        is_dir: entry.is_dir,
        expanded: entry.expanded,
        is_root: entry.is_root,
    }))
}

fn target_dir_for(node: &CurrentNode) -> String {
    if node.is_dir || node.is_root {
        return node.path.clone();
    }
    Path::new(&node.path)
        .parent()
        .map_or_else(|| node.path.clone(), |p| p.to_string_lossy().to_string())
}

fn base_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |n| n.to_string_lossy().to_string())
}

fn create_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    let parent_dir = target_dir_for(&node);
    let cb = lua.create_function(move |lua, raw: String| {
        if raw.trim().is_empty() {
            return Ok(());
        }
        match crate::core::create_entry(Path::new(&parent_dir), &raw) {
            Ok(created) => {
                {
                    let mut st = nvim::state_mut::<TreeState>(lua)?;
                    st.expanded.insert(parent_dir.clone());
                }
                refresh_inner(lua)?;
                Toast::success(
                    lua,
                    &format!("Created {}", base_name(&created.to_string_lossy())),
                )
            }
            Err(err) => Toast::warn(lua, &format!("Create failed: {err}")),
        }
    })?;
    let _ = Input::prompt(
        lua,
        InputOpts::default()
            .with_title("New File / Dir (end with /)")
            .with_prompt("> "),
        cb,
    )?;
    Ok(())
}

fn rename_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    if node.is_root {
        return Toast::warn(lua, "Cannot rename root directory");
    }
    let old_path = node.path.clone();
    let old_name = base_name(&old_path);
    let cb = lua.create_function(move |lua, raw: String| {
        if raw.trim().is_empty() || raw.trim() == old_name {
            return Ok(());
        }
        match crate::core::rename_entry(Path::new(&old_path), &raw) {
            Ok(new_path) => {
                refresh_inner(lua)?;
                Toast::success(
                    lua,
                    &format!("Renamed to {}", base_name(&new_path.to_string_lossy())),
                )
            }
            Err(err) => Toast::warn(lua, &format!("Rename failed: {err}")),
        }
    })?;
    let _ = Input::prompt(
        lua,
        InputOpts::default()
            .with_title("Rename")
            .with_prompt("> ")
            .with_default(base_name(&node.path)),
        cb,
    )?;
    Ok(())
}

fn delete_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    if node.is_root {
        return Toast::warn(lua, "Cannot delete root directory");
    }
    let path = node.path;
    let name = base_name(&path);
    let name_for_cb = name.clone();
    let kind_label = if node.is_dir { "directory" } else { "file" };
    let on_confirm =
        lua.create_function(
            move |lua, ()| match crate::core::delete_entry(Path::new(&path)) {
                Ok(()) => {
                    let _ = nvim::api(lua)?.cmd("redrawtabline");
                    refresh_inner(lua)?;
                    Toast::info(lua, &format!("Deleted {name_for_cb}"))
                }
                Err(err) => Toast::warn(lua, &format!("Delete failed: {err}")),
            },
        )?;
    Confirm::open(
        lua,
        ConfirmOpts::default()
            .with_title("Delete")
            .with_message(format!("Delete {kind_label} \"{name}\"?"))
            .with_confirm_label("Delete")
            .with_cancel_label("Cancel"),
        on_confirm,
    )?;
    Ok(())
}

fn copy_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    if node.is_root {
        return Toast::warn(lua, "Cannot copy root directory");
    }
    let name = base_name(&node.path);
    nvim::state_mut::<TreeState>(lua)?.clipboard = Some(Clipboard {
        path: node.path,
        cut: false,
    });
    Toast::info(lua, &format!("Copied {name}"))
}

fn cut_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    if node.is_root {
        return Toast::warn(lua, "Cannot cut root directory");
    }
    let name = base_name(&node.path);
    nvim::state_mut::<TreeState>(lua)?.clipboard = Some(Clipboard {
        path: node.path,
        cut: true,
    });
    Toast::info(lua, &format!("Cut {name}"))
}

fn paste_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    let clip = {
        let st = nvim::state_ref::<TreeState>(lua)?;
        st.clipboard.as_ref().map(|c| (c.path.clone(), c.cut))
    };
    let Some((src, is_cut)) = clip else {
        return Toast::info(lua, "Clipboard is empty");
    };
    let dest_dir = target_dir_for(&node);
    let result = if is_cut {
        crate::core::move_entry(Path::new(&src), Path::new(&dest_dir))
    } else {
        crate::core::copy_entry(Path::new(&src), Path::new(&dest_dir))
    };
    match result {
        Ok(dest) => {
            let mut st = nvim::state_mut::<TreeState>(lua)?;
            if is_cut {
                st.clipboard = None;
            }
            st.expanded.insert(dest_dir);
            drop(st);
            refresh_inner(lua)?;
            let verb = if is_cut { "Moved" } else { "Copied" };
            Toast::success(
                lua,
                &format!("{verb} {}", base_name(&dest.to_string_lossy())),
            )
        }
        Err(err) => Toast::warn(lua, &format!("Paste failed: {err}")),
    }
}

fn yank_path_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    let api = nvim::api(lua)?;
    let _ = api.setreg("+", &node.path);
    let _ = api.setreg("\"", &node.path);
    Toast::info(lua, &format!("Yanked {}", base_name(&node.path)))
}

fn activate_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    let (tree_win, path, is_dir, is_root) = (node.win, node.path, node.is_dir, node.is_root);

    if is_root {
        {
            let mut st = nvim::state_mut::<TreeState>(lua)?;
            st.root_expanded = !st.root_expanded;
        }
        return refresh_inner(lua);
    }

    if is_dir {
        {
            let mut st = nvim::state_mut::<TreeState>(lua)?;
            if !st.expanded.remove(&path) {
                st.expanded.insert(path);
            }
        }
        return refresh_inner(lua);
    }

    let width = effective_width(lua);
    let target = panel::find_center_win(lua)?;
    let api = nvim::api(lua)?;
    if let Some(target_win) = target {
        api.set_current_win(target_win)?;
    } else {
        api.cmd("rightbelow vsplit")?;
        if api.win_is_valid(tree_win)? {
            api.win_set_width(tree_win, width)?;
        }
    }
    let escaped = api.fnameescape(&path)?;
    api.cmd(&format!("edit {escaped}"))?;
    api.cmd("redrawtabline")?;
    Ok(())
}

fn collapse_or_parent_inner(lua: &Lua) -> LuaResult<()> {
    let Some(node) = current_node(lua)? else {
        return Ok(());
    };
    let (win, path, is_dir, expanded, is_root) = (
        node.win,
        node.path,
        node.is_dir,
        node.expanded,
        node.is_root,
    );

    if is_root {
        if expanded {
            {
                let mut st = nvim::state_mut::<TreeState>(lua)?;
                st.root_expanded = false;
            }
            return refresh_inner(lua);
        }
        return Ok(());
    }

    if is_dir && expanded {
        {
            let mut st = nvim::state_mut::<TreeState>(lua)?;
            st.expanded.remove(&path);
        }
        return refresh_inner(lua);
    }

    let api = nvim::api(lua)?;
    let parent = api.fnamemodify(&path, ":h")?;
    let parent_idx = {
        let st = nvim::state_ref::<TreeState>(lua)?;
        st.nodes.iter().position(|n| n.path == parent)
    };
    if let Some(idx) = parent_idx {
        // safe: buffer line index fits well within i64.
        api.win_set_cursor(lua, win, (idx + 1) as i64, 0)?;
    }
    Ok(())
}

fn toggle_hidden_inner(lua: &Lua) -> LuaResult<()> {
    let current_override = nvim::state_ref::<TreeState>(lua)?.show_hidden_override;
    let next = !effective_show_hidden(lua, current_override);
    nvim::state_mut::<TreeState>(lua)?.show_hidden_override = Some(next);
    refresh_inner(lua)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    let win_opt = {
        let mut st = nvim::state_mut::<TreeState>(lua)?;
        let w = st.win.take();
        st.buf = None;
        st.nodes.clear();
        w
    };
    let api = nvim::api(lua)?;
    if let Some(win) = win_opt {
        if api.win_is_valid(win).unwrap_or(false) {
            let _ = api.win_close(win, true);
        }
    }
    drop(api);
    panel::unregister(lua, crate::PLUGIN_ID)?;
    let _ = nvim::api(lua)?.cmd("redrawtabline");
    Ok(())
}

fn open_inner(lua: &Lua, root_arg: Option<String>) -> LuaResult<()> {
    if let Some(ref root) = root_arg {
        if !root.is_empty() {
            let mut st = nvim::state_mut::<TreeState>(lua)?;
            if st.root.as_deref() != Some(root.as_str()) {
                st.expanded.clear();
                st.root_expanded = true;
            }
            st.root = Some(root.clone());
        }
    } else {
        let needs_root = nvim::state_ref::<TreeState>(lua)?.root.is_none();
        if needs_root {
            let cwd = nvim::api(lua)?.getcwd()?;
            nvim::state_mut::<TreeState>(lua)?.root = Some(cwd);
        }
    }

    if is_open_inner(lua)? {
        let win = nvim::state_ref::<TreeState>(lua)?
            .win
            .context("tree window is not open")
            .map_err(nvim::to_lua_err)?;
        nvim::api(lua)?.set_current_win(win)?;
        return refresh_inner(lua);
    }

    let width = effective_width(lua);
    let (win, buf) = {
        let api = nvim::api(lua)?;
        let buf = api.create_buf(false, true)?;
        api.set_buf_option(lua, buf, "buftype", "nofile")?;
        api.set_buf_option(lua, buf, "bufhidden", "wipe")?;
        api.set_buf_option(lua, buf, "swapfile", false)?;
        api.set_buf_option(lua, buf, "modifiable", false)?;
        api.set_buf_option(lua, buf, "filetype", "nvim_core_tree")?;

        api.cmd(&format!("topleft vertical {width}split"))?;
        let win = api.get_current_win()?;
        api.win_set_buf(win, buf)?;

        api.set_win_option(lua, win, "number", false)?;
        api.set_win_option(lua, win, "relativenumber", false)?;
        api.set_win_option(lua, win, "signcolumn", "no")?;
        api.set_win_option(lua, win, "foldcolumn", "0")?;
        api.set_win_option(lua, win, "wrap", false)?;
        api.set_win_option(lua, win, "cursorline", true)?;
        api.set_win_option(lua, win, "winfixwidth", true)?;
        api.set_win_option(
            lua,
            win,
            "winhighlight",
            "Normal:NvimCoreTreeText,EndOfBuffer:NvimCoreTreeText,WinSeparator:NvimCoreTreeIndentGuide",
        )?;

        let map_opts = lua.create_table_with_capacity(0, 3)?;
        map_opts.set("buffer", buf)?;
        map_opts.set("nowait", true)?;
        map_opts.set("silent", true)?;

        api.keymap_set(
            "n",
            "<CR>",
            lua.create_function(|lua, ()| activate_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "l",
            lua.create_function(|lua, ()| activate_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "h",
            lua.create_function(|lua, ()| collapse_or_parent_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "H",
            lua.create_function(|lua, ()| toggle_hidden_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "R",
            lua.create_function(|lua, ()| refresh_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "a",
            lua.create_function(|lua, ()| create_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "r",
            lua.create_function(|lua, ()| rename_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "d",
            lua.create_function(|lua, ()| delete_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "y",
            lua.create_function(|lua, ()| copy_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "x",
            lua.create_function(|lua, ()| cut_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "p",
            lua.create_function(|lua, ()| paste_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "Y",
            lua.create_function(|lua, ()| yank_path_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "q",
            lua.create_function(|lua, ()| close_inner(lua))?,
            &map_opts,
        )?;

        let augroup = api.create_augroup(lua, &format!("NvimCoreTree_{buf}"), true)?;
        let write_opts = lua.create_table_with_capacity(0, 2)?;
        write_opts.set("group", augroup)?;
        write_opts.set(
            "callback",
            lua.create_function(|lua, ()| {
                if is_open_inner(lua)? {
                    refresh_inner(lua)?;
                }
                Ok(())
            })?,
        )?;
        api.create_autocmd("BufWritePost", &write_opts)?;

        let close_opts = lua.create_table_with_capacity(0, 3)?;
        close_opts.set("group", augroup)?;
        close_opts.set("buffer", buf)?;
        close_opts.set(
            "callback",
            lua.create_function(move |lua, ev: LuaTable| {
                let matched: Option<String> = ev.get("match")?;
                if matched.and_then(|s| s.parse::<i64>().ok()) == Some(win) {
                    {
                        let mut st = nvim::state_mut::<TreeState>(lua)?;
                        st.win = None;
                        st.buf = None;
                        st.nodes.clear();
                    }
                    let api = nvim::api(lua)?;
                    let _ = api.del_augroup_by_id(augroup);
                    drop(api);
                    sync_tree_cursor(lua)?;
                    panel::unregister(lua, crate::PLUGIN_ID)?;
                    nvim::api(lua)?.schedule(lua.create_function(|lua, ()| {
                        let _ = nvim::api(lua)?.cmd("redrawtabline");
                        Ok(())
                    })?)?;
                }
                Ok(())
            })?,
        )?;
        api.create_autocmd("WinClosed", &close_opts)?;

        (win, buf)
    };

    {
        let mut st = nvim::state_mut::<TreeState>(lua)?;
        st.win = Some(win);
        st.buf = Some(buf);
    }
    let fixed_size = effective_width(lua);
    panel::register(
        lua,
        PanelEntry {
            slot: PanelSlot::Left,
            id: crate::PLUGIN_ID,
            title: " Explorer",
            win,
            buf,
            fixed_size,
        },
    )?;

    refresh_inner(lua)?;
    sync_tree_cursor(lua)?;
    let _ = nvim::api(lua)?.cmd("redrawtabline");
    Ok(())
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<TreeState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let augroup = api.create_augroup(lua, "NvimCoreTreeSetup", true)?;

    let cs_opts = lua.create_table_with_capacity(0, 2)?;
    cs_opts.set("group", augroup)?;
    cs_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let _ = define_indent_hl(lua);
            Ok(())
        })?,
    )?;
    api.create_autocmd("ColorScheme", &cs_opts)?;

    let stdin_opts = lua.create_table_with_capacity(0, 2)?;
    stdin_opts.set("group", augroup)?;
    stdin_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            nvim::state_mut::<TreeState>(lua)?.started_with_stdin = true;
            Ok(())
        })?,
    )?;
    api.create_autocmd("StdinReadPre", &stdin_opts)?;

    let enter_opts = lua.create_table_with_capacity(0, 3)?;
    enter_opts.set("group", augroup)?;
    enter_opts.set("nested", true)?;
    enter_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            if !TreePlugin::settings(lua).get(crate::keys::AUTO_OPEN) {
                return Ok(());
            }
            let stdin = nvim::state_ref::<TreeState>(lua)?.started_with_stdin;
            if stdin {
                return Ok(());
            }
            let (argc, has_ui) = {
                let api = nvim::api(lua)?;
                (api.argc()?, api.has_ui()?)
            };
            if argc == 0 && has_ui {
                let prev_win = nvim::api(lua)?.get_current_win().ok();
                open_inner(lua, None)?;
                if let Some(win) = prev_win {
                    let api = nvim::api(lua)?;
                    if api.win_is_valid(win).unwrap_or(false) && panel::is_center_win(lua, win) {
                        let _ = api.set_current_win(win);
                    }
                }
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("VimEnter", &enter_opts)?;

    // Keep the tree sidebar at its configured width whenever another normal window exists
    // (e.g. after splitting from a solo tree window via scratch, finder, or `:vsplit`).
    let resize_guard = lua.create_function(|lua, ()| {
        let tree_win = nvim::state_ref::<TreeState>(lua)?.win;
        let Some(win) = tree_win else {
            return Ok(());
        };
        let api = nvim::api(lua)?;
        if !api.win_is_valid(win).unwrap_or(false) {
            return Ok(());
        }
        if api.find_editor_win(lua, Some(win))?.is_some() {
            let target_w = effective_width(lua);
            if api.win_get_width(win).unwrap_or(target_w) != target_w {
                let _ = api.win_set_width(win, target_w);
            }
        }
        Ok(())
    })?;
    let win_new_opts = lua.create_table_with_capacity(0, 2)?;
    win_new_opts.set("group", augroup)?;
    win_new_opts.set("callback", resize_guard.clone())?;
    api.create_autocmd("WinNew", &win_new_opts)?;

    let buf_enter_opts = lua.create_table_with_capacity(0, 2)?;
    buf_enter_opts.set("group", augroup)?;
    buf_enter_opts.set("callback", resize_guard)?;
    api.create_autocmd("BufWinEnter", &buf_enter_opts)?;

    let cursor_opts = lua.create_table_with_capacity(0, 2)?;
    cursor_opts.set("group", augroup)?;
    cursor_opts.set(
        "callback",
        lua.create_function(|lua, ()| sync_tree_cursor(lua))?,
    )?;
    for event in ["BufEnter", "WinEnter"] {
        api.create_autocmd(event, &cursor_opts)?;
    }
    Ok(())
}

fn collect_ancestor_dirs(root: &Path, target: &Path) -> Option<Vec<String>> {
    if !target.starts_with(root) {
        return None;
    }
    let mut dirs = Vec::new();
    let mut cur = target.parent();
    while let Some(dir) = cur {
        if dir == root || !dir.starts_with(root) {
            break;
        }
        dirs.push(dir.to_string_lossy().into_owned());
        cur = dir.parent();
    }
    Some(dirs)
}

pub fn reveal_current_file(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let cur_buf = api.get_current_buf()?;
    let buf_name = api.buf_get_name(cur_buf)?;
    let tree_buf = nvim::state_ref::<TreeState>(lua)?.buf;
    if tree_buf == Some(cur_buf) || buf_name.is_empty() {
        return Toast::info(lua, "No file buffer to reveal");
    }
    let target_raw = Path::new(&buf_name);
    if !target_raw.exists() {
        return Toast::info(lua, "Current buffer file does not exist on disk");
    }
    let cwd = api.getcwd()?;
    drop(api);

    if !is_open_inner(lua)? {
        open_inner(lua, Some(cwd.clone()))?;
    }

    let root_str = nvim::state_ref::<TreeState>(lua)?
        .root
        .clone()
        .unwrap_or(cwd);
    let root_canon =
        std::fs::canonicalize(&root_str).unwrap_or_else(|_| Path::new(&root_str).to_path_buf());
    let target_canon =
        std::fs::canonicalize(target_raw).unwrap_or_else(|_| target_raw.to_path_buf());

    let Some(ancestors) = collect_ancestor_dirs(&root_canon, &target_canon) else {
        return Toast::info(lua, "Current file is outside the tree root");
    };

    // Match the exact string form used by `build_tree` (non-canonicalized root prefix).
    let target_rel = target_canon
        .strip_prefix(&root_canon)
        .ok()
        .map(|rel| Path::new(&root_str).join(rel));

    {
        let mut st = nvim::state_mut::<TreeState>(lua)?;
        st.root_expanded = true;
        if let Some(rel_target) = target_rel.as_deref() {
            let mut cur = rel_target.parent();
            while let Some(dir) = cur {
                if dir == Path::new(&root_str) || !dir.starts_with(&root_str) {
                    break;
                }
                st.expanded.insert(dir.to_string_lossy().into_owned());
                cur = dir.parent();
            }
        } else {
            for dir in ancestors {
                st.expanded.insert(dir);
            }
        }
    }

    refresh_inner(lua)?;

    let target_norm = target_canon.to_string_lossy().replace('\\', "/");
    let target_rel_norm = target_rel
        .as_deref()
        .map(|p| p.to_string_lossy().replace('\\', "/"));

    let (win_opt, row_opt) = {
        let st = nvim::state_ref::<TreeState>(lua)?;
        let row = st.nodes.iter().position(|n| {
            let n_norm = n.path.replace('\\', "/");
            n_norm == target_norm || target_rel_norm.as_deref() == Some(n_norm.as_str())
        });
        (st.win, row.map(|i| i + 1))
    };

    if let (Some(win), Some(row)) = (win_opt, row_opt) {
        let api = nvim::api(lua)?;
        if api.win_is_valid(win)? {
            api.set_current_win(win)?;
            let row_i64 = i64::try_from(row).unwrap_or(1).max(1);
            api.win_set_cursor(lua, win, row_i64, 0)?;
        }
    } else {
        Toast::info(lua, "File is hidden; press H in tree to show hidden files")?;
    }
    Ok(())
}

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    if is_open_inner(lua)? {
        close_inner(lua)
    } else {
        open_inner(lua, None)
    }
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;

    // Low-level list API kept for direct callers and tests.
    tbl.set(
        "list",
        lua.create_function(
            |lua,
             (root, expanded_dirs, show_hidden, include_git): (
                String,
                Vec<String>,
                bool,
                Option<bool>,
            )| {
                let nodes = crate::build_tree(&root, &expanded_dirs, show_hidden);
                let git_map = include_git
                    .unwrap_or(false)
                    .then(|| nvim_git::repo_status(&root));

                let out = lua.create_table_with_capacity(nodes.len(), 0)?;
                for (idx, node) in nodes.into_iter().enumerate() {
                    let row = lua.create_table_with_capacity(0, 6)?;
                    if let Some(ref map) = git_map {
                        let key = node.path.replace('\\', "/");
                        if let Some(status) = map.get(&key) {
                            row.set("git_status", status.as_str())?;
                        }
                    }
                    row.set("path", node.path)?;
                    row.set("name", node.name)?;
                    row.set("depth", node.depth)?;
                    row.set("is_dir", node.is_dir)?;
                    row.set("expanded", node.expanded)?;
                    out.set(idx + 1, row)?;
                }

                if let Some(ref map) = git_map {
                    let root_key = root.replace('\\', "/");
                    if let Some(status) = map.get(&root_key) {
                        out.set("root_git_status", status.as_str())?;
                    }
                }
                Ok(out)
            },
        )?,
    )?;

    tbl.set(
        "is_open",
        lua.create_function(|lua, ()| is_open_inner(lua))?,
    )?;
    tbl.set(
        "width",
        lua.create_function(|lua, ()| {
            if !is_open_inner(lua)? {
                return Ok(0);
            }
            let win = nvim::state_ref::<TreeState>(lua)?
                .win
                .context("tree window is not open")
                .map_err(nvim::to_lua_err)?;
            nvim::api(lua)?.win_get_width(win)
        })?,
    )?;
    tbl.set(
        "root_name",
        lua.create_function(|lua, ()| root_name_inner(lua))?,
    )?;
    tbl.set(
        "open",
        lua.create_function(|lua, root: Option<String>| open_inner(lua, root))?,
    )?;
    tbl.set("close", lua.create_function(|lua, ()| close_inner(lua))?)?;
    tbl.set("toggle", lua.create_function(|lua, ()| toggle(lua))?)?;
    tbl.set(
        "reveal",
        lua.create_function(|lua, ()| reveal_current_file(lua))?,
    )?;
    tbl.set(
        "refresh",
        lua.create_function(|lua, ()| refresh_inner(lua))?,
    )?;
    tbl.set(
        "activate",
        lua.create_function(|lua, ()| activate_inner(lua))?,
    )?;
    tbl.set(
        "collapse_or_parent",
        lua.create_function(|lua, ()| collapse_or_parent_inner(lua))?,
    )?;
    tbl.set(
        "toggle_hidden",
        lua.create_function(|lua, ()| toggle_hidden_inner(lua))?,
    )?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;

    Ok(tbl)
}
