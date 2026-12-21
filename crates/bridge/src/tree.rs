//! Left-side project file tree sidebar implemented in Rust via `crate::nvim::NvimApi`.

use std::collections::HashSet;

use mlua::prelude::*;

use crate::nvim;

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
    show_hidden_override: Option<bool>,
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
            show_hidden_override: None,
            started_with_stdin: false,
            setup_done: false,
        }
    }
}

fn ensure_state(lua: &Lua) {
    if lua.app_data_ref::<TreeState>().is_none() {
        lua.set_app_data(TreeState::default());
    }
}

fn setting_get(lua: &Lua, key: &str) -> LuaResult<LuaValue> {
    let require: LuaFunction = lua.globals().get("require")?;
    let settings: LuaTable = require.call("config.settings")?;
    let get: LuaFunction = settings.get("get")?;
    get.call(("tree", key))
}

fn effective_show_hidden(lua: &Lua, override_val: Option<bool>) -> bool {
    if let Some(v) = override_val {
        return v;
    }
    matches!(setting_get(lua, "show_hidden"), Ok(LuaValue::Boolean(true)))
}

fn effective_git_status(lua: &Lua) -> bool {
    !matches!(setting_get(lua, "git_status"), Ok(LuaValue::Boolean(false)))
}

fn effective_width(lua: &Lua) -> i64 {
    match setting_get(lua, "width") {
        Ok(LuaValue::Integer(n)) if n >= 18 => n.min(80),
        Ok(LuaValue::Number(n)) if n >= 18.0 => (n.floor() as i64).min(80),
        _ => 30,
    }
}

fn effective_auto_open(lua: &Lua) -> bool {
    !matches!(setting_get(lua, "auto_open"), Ok(LuaValue::Boolean(false)))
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
    ensure_state(lua);
    let (win, buf) = {
        let st = lua.app_data_ref::<TreeState>().expect("TreeState present");
        (st.win, st.buf)
    };
    let (Some(w), Some(b)) = (win, buf) else {
        return Ok(false);
    };
    let api = nvim::api(lua)?;
    Ok(api.win_is_valid(w)? && api.buf_is_valid(b)?)
}

fn root_name_inner(lua: &Lua) -> LuaResult<String> {
    ensure_state(lua);
    let stored_root = {
        let st = lua.app_data_ref::<TreeState>().expect("TreeState present");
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

fn refresh_inner(lua: &Lua) -> LuaResult<()> {
    if !is_open_inner(lua)? {
        return Ok(());
    }

    let (win, buf, ns_opt, stored_root, root_expanded, expanded_dirs, show_hidden_override) = {
        let st = lua.app_data_ref::<TreeState>().expect("TreeState present");
        (
            st.win.expect("open"),
            st.buf.expect("open"),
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
        let (prev_line, _) = api.win_get_cursor(win)?;
        let ns = match ns_opt {
            Some(n) => n,
            None => api.create_namespace("nvim_core_tree")?,
        };
        (root, label, prev_line, ns)
    };

    let show_hidden = effective_show_hidden(lua, show_hidden_override);
    let include_git = effective_git_status(lua);
    let raw_nodes = nvim_tree::build_tree(&root, &expanded_dirs, show_hidden);
    let git_map = include_git.then(|| nvim_git::repo_status(&root));

    let mut lines: Vec<String> = Vec::new();
    let mut hls: Vec<(i64, i64, i64, &'static str)> = Vec::new();
    let mut entries: Vec<TreeNodeEntry> = Vec::new();

    let root_prefix = if root_expanded { "▾ " } else { "▸ " };
    let root_text = format!("{root_prefix}{root_label}");
    if let Some(ref map) = git_map {
        let root_key = root.replace('\\', "/");
        if let Some(status) = map.get(&root_key) {
            if let Some(hl) = git_hl_group(status.as_str()) {
                hls.push((0, 0, root_text.len() as i64, hl));
            }
        }
    }
    lines.push(root_text);
    entries.push(TreeNodeEntry {
        path: root.clone(),
        is_dir: true,
        expanded: root_expanded,
        is_root: true,
    });

    if root_expanded {
        for node in raw_nodes {
            let indent_bytes = (node.depth + 1) * 2;
            let indent = " ".repeat(indent_bytes);
            let prefix = if node.is_dir {
                if node.expanded { "▾ " } else { "▸ " }
            } else {
                "  "
            };
            let text = format!("{indent}{prefix}{}", node.name);
            let row = lines.len() as i64;

            if let Some(ref map) = git_map {
                let key = node.path.replace('\\', "/");
                if let Some(status) = map.get(&key) {
                    if let Some(hl) = git_hl_group(status.as_str()) {
                        let col_start = if node.is_dir {
                            indent.len()
                        } else {
                            indent.len() + prefix.len()
                        };
                        hls.push((row, col_start as i64, text.len() as i64, hl));
                    }
                }
            }

            lines.push(text);
            entries.push(TreeNodeEntry {
                path: node.path,
                is_dir: node.is_dir,
                expanded: node.expanded,
                is_root: false,
            });
        }
    }

    let line_count = lines.len() as i64;
    {
        let api = nvim::api(lua)?;
        api.set_buf_option(lua, buf, "modifiable", true)?;
        api.buf_set_lines(buf, 0, -1, false, lines)?;
        api.set_buf_option(lua, buf, "modifiable", false)?;
        api.buf_clear_namespace(buf, ns, 0, -1)?;
        for (line, col_start, col_end, group) in hls {
            api.buf_set_extmark(lua, buf, ns, line, col_start, col_end, group)?;
        }
        let target_line = prev_line.min(line_count.max(1));
        api.win_set_cursor(lua, win, target_line, 0)?;
    }

    let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
    st.root = Some(root);
    st.ns = Some(ns);
    st.nodes = entries;
    Ok(())
}

fn current_node(lua: &Lua) -> LuaResult<Option<(i64, String, bool, bool, bool)>> {
    if !is_open_inner(lua)? {
        return Ok(None);
    }
    let win = lua
        .app_data_ref::<TreeState>()
        .expect("TreeState present")
        .win
        .expect("open");
    let (line, _) = nvim::api(lua)?.win_get_cursor(win)?;
    let st = lua.app_data_ref::<TreeState>().expect("TreeState present");
    let Some(entry) = st.nodes.get((line - 1).max(0) as usize) else {
        return Ok(None);
    };
    Ok(Some((
        win,
        entry.path.clone(),
        entry.is_dir,
        entry.expanded,
        entry.is_root,
    )))
}

fn activate_inner(lua: &Lua) -> LuaResult<()> {
    let Some((tree_win, path, is_dir, _expanded, is_root)) = current_node(lua)? else {
        return Ok(());
    };

    if is_root {
        {
            let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
            st.root_expanded = !st.root_expanded;
        }
        return refresh_inner(lua);
    }

    if is_dir {
        {
            let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
            if !st.expanded.remove(&path) {
                st.expanded.insert(path);
            }
        }
        return refresh_inner(lua);
    }

    let width = effective_width(lua);
    let api = nvim::api(lua)?;
    if let Some(target) = api.find_editor_win(lua, Some(tree_win))? {
        api.set_current_win(target)?;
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
    let Some((win, path, is_dir, expanded, is_root)) = current_node(lua)? else {
        return Ok(());
    };

    if is_root {
        if expanded {
            {
                let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
                st.root_expanded = false;
            }
            return refresh_inner(lua);
        }
        return Ok(());
    }

    if is_dir && expanded {
        {
            let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
            st.expanded.remove(&path);
        }
        return refresh_inner(lua);
    }

    let api = nvim::api(lua)?;
    let parent = api.fnamemodify(&path, ":h")?;
    let parent_idx = {
        let st = lua.app_data_ref::<TreeState>().expect("TreeState present");
        st.nodes.iter().position(|n| n.path == parent)
    };
    if let Some(idx) = parent_idx {
        api.win_set_cursor(lua, win, (idx + 1) as i64, 0)?;
    }
    Ok(())
}

fn toggle_hidden_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let current_override = lua
        .app_data_ref::<TreeState>()
        .expect("TreeState present")
        .show_hidden_override;
    let next = !effective_show_hidden(lua, current_override);
    lua.app_data_mut::<TreeState>()
        .expect("TreeState present")
        .show_hidden_override = Some(next);
    refresh_inner(lua)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let win_opt = {
        let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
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
    let _ = api.cmd("redrawtabline");
    Ok(())
}

fn open_inner(lua: &Lua, root_arg: Option<String>) -> LuaResult<()> {
    ensure_state(lua);
    if let Some(ref root) = root_arg {
        if !root.is_empty() {
            let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
            if st.root.as_deref() != Some(root.as_str()) {
                st.expanded.clear();
                st.root_expanded = true;
            }
            st.root = Some(root.clone());
        }
    } else {
        let needs_root = lua
            .app_data_ref::<TreeState>()
            .expect("TreeState present")
            .root
            .is_none();
        if needs_root {
            let cwd = nvim::api(lua)?.getcwd()?;
            lua.app_data_mut::<TreeState>()
                .expect("TreeState present")
                .root = Some(cwd);
        }
    }

    if is_open_inner(lua)? {
        let win = lua
            .app_data_ref::<TreeState>()
            .expect("TreeState present")
            .win
            .expect("open");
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
        api.set_win_option(lua, win, "winhighlight", "Normal:Normal,EndOfBuffer:Normal")?;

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
                        let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
                        st.win = None;
                        st.buf = None;
                        st.nodes.clear();
                    }
                    let api = nvim::api(lua)?;
                    let _ = api.del_augroup_by_id(augroup);
                    let vim: LuaTable = lua.globals().get("vim")?;
                    let schedule: LuaFunction = vim.get("schedule")?;
                    schedule.call::<()>(lua.create_function(|lua, ()| {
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
        let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
        st.win = Some(win);
        st.buf = Some(buf);
    }

    refresh_inner(lua)?;
    let _ = nvim::api(lua)?.cmd("redrawtabline");
    Ok(())
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    {
        let mut st = lua.app_data_mut::<TreeState>().expect("TreeState present");
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let augroup = api.create_augroup(lua, "NvimCoreTreeSetup", true)?;

    let stdin_opts = lua.create_table_with_capacity(0, 2)?;
    stdin_opts.set("group", augroup)?;
    stdin_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            ensure_state(lua);
            lua.app_data_mut::<TreeState>()
                .expect("TreeState present")
                .started_with_stdin = true;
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
            if !effective_auto_open(lua) {
                return Ok(());
            }
            let stdin = lua
                .app_data_ref::<TreeState>()
                .expect("TreeState present")
                .started_with_stdin;
            if stdin {
                return Ok(());
            }
            let (argc, has_ui) = {
                let api = nvim::api(lua)?;
                (api.argc()?, api.has_ui()?)
            };
            if argc == 0 && has_ui {
                open_inner(lua, None)?;
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("VimEnter", &enter_opts)?;
    Ok(())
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
                let nodes = nvim_tree::build_tree(&root, &expanded_dirs, show_hidden);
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
            let win = lua
                .app_data_ref::<TreeState>()
                .expect("TreeState present")
                .win
                .expect("open");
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
    tbl.set(
        "toggle",
        lua.create_function(|lua, ()| {
            if is_open_inner(lua)? {
                close_inner(lua)
            } else {
                open_inner(lua, None)
            }
        })?,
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
