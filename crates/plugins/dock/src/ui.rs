//! Neovim integration for the configurable Zed-inspired `dock` plugin.

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};

use crate::{
    DockPlugin,
    config::keys,
    core::{DockLayoutConfig, DockRenderData, compose_dock},
};

#[derive(Default)]
struct DockState {
    cached_branch: Option<String>,
    last_file_buf: Option<i64>,
    setup_done: bool,
}

struct ResolvedTarget {
    win: i64,
    buf: i64,
    from_fallback: bool,
}

fn define_highlights(lua: &Lua) -> LuaResult<()> {
    let vim: LuaTable = lua.globals().get("vim")?;
    let api_tbl: LuaTable = vim.get("api")?;
    let set_hl: LuaFunction = api_tbl.get("nvim_set_hl")?;

    let groups: &[(&str, &str, &str)] = &[
        ("NvimCoreDockModeNormal", "#1e1e2e", "#98c379"),
        ("NvimCoreDockModeInsert", "#1e1e2e", "#61afef"),
        ("NvimCoreDockModeVisual", "#1e1e2e", "#c678dd"),
        ("NvimCoreDockModeCommand", "#1e1e2e", "#e5c07b"),
        ("NvimCoreDockModeReplace", "#1e1e2e", "#e06c75"),
    ];
    for (name, fg, bg) in groups {
        let spec = lua.create_table_with_capacity(0, 3)?;
        spec.set("fg", *fg)?;
        spec.set("bg", *bg)?;
        spec.set("bold", true)?;
        let _ = set_hl.call::<()>((0, *name, spec));
    }

    // Match the StatusLine background so zone dividers blend seamlessly without a dark gap.
    let get_hl: LuaFunction = api_tbl.get("nvim_get_hl")?;
    let sl_opts = lua.create_table_with_capacity(0, 2)?;
    sl_opts.set("name", "StatusLine")?;
    sl_opts.set("link", false)?;
    let sl_hl: LuaTable = get_hl.call((0, sl_opts))?;
    let sep_opts = lua.create_table_with_capacity(0, 2)?;
    sep_opts.set("name", "Comment")?;
    sep_opts.set("link", false)?;
    let fg_hl: LuaTable = get_hl.call((0, sep_opts))?;

    let div_spec = lua.create_table_with_capacity(0, 2)?;
    if let Ok(bg) = sl_hl.get::<i64>("bg") {
        div_spec.set("bg", bg)?;
    }
    if let Ok(fg) = fg_hl.get::<i64>("fg") {
        div_spec.set("fg", fg)?;
    }
    let _ = set_hl.call::<()>((0, "NvimCoreDockSeparator", div_spec));

    let active_spec = lua.create_table_with_capacity(0, 3)?;
    if let Ok(bg) = sl_hl.get::<i64>("bg") {
        active_spec.set("bg", bg)?;
    }
    active_spec.set("fg", "#61afef")?;
    active_spec.set("bold", true)?;
    let _ = set_hl.call::<()>((0, "NvimCoreDockActionActive", active_spec));
    Ok(())
}

fn require_core_module(lua: &Lua, name: &str) -> LuaResult<Option<LuaTable>> {
    let package: LuaTable = lua.globals().get("package")?;
    let loaded: LuaTable = package.get("loaded")?;
    let core: LuaValue = loaded.get("nvim_core")?;
    let LuaValue::Table(core_tbl) = core else {
        return Ok(None);
    };
    let module: LuaValue = core_tbl.get(name)?;
    match module {
        LuaValue::Table(tbl) => Ok(Some(tbl)),
        _ => Ok(None),
    }
}

fn refresh_branch(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let cwd = api.getcwd().unwrap_or_default();
    drop(api);

    let branch = if let Some(git_tbl) = require_core_module(lua, "git")? {
        if let Ok(branch_fn) = git_tbl.get::<LuaFunction>("branch") {
            branch_fn.call::<Option<String>>(cwd).ok().flatten()
        } else {
            None
        }
    } else {
        None
    };

    let filtered = branch.filter(|b| !b.is_empty());
    nvim::state_mut::<DockState>(lua)?.cached_branch = filtered;
    Ok(())
}

fn is_editor_win(lua: &Lua, win: i64) -> bool {
    let Ok(api) = nvim::api(lua) else {
        return false;
    };
    if !api.win_is_valid(win).unwrap_or(false) {
        return false;
    }
    let Ok(vim) = lua.globals().get::<LuaTable>("vim") else {
        return false;
    };
    let Ok(api_tbl) = vim.get::<LuaTable>("api") else {
        return false;
    };
    if let Ok(get_cfg) = api_tbl.get::<LuaFunction>("nvim_win_get_config") {
        if let Ok(cfg) = get_cfg.call::<LuaTable>(win) {
            if let Ok(rel) = cfg.get::<String>("relative") {
                if !rel.is_empty() {
                    return false;
                }
            }
        }
    }
    let Ok(buf) = api.win_get_buf(win) else {
        return false;
    };
    let buftype = api
        .get_buf_option_str(lua, buf, "buftype")
        .unwrap_or_default();
    let filetype = api
        .get_buf_option_str(lua, buf, "filetype")
        .unwrap_or_default();
    buftype != "terminal" && filetype != "nvim_core_tree"
}

fn tabpage_wins(lua: &Lua) -> Vec<i64> {
    let Ok(vim) = lua.globals().get::<LuaTable>("vim") else {
        return Vec::new();
    };
    let Ok(api_tbl) = vim.get::<LuaTable>("api") else {
        return Vec::new();
    };
    let Ok(list_wins) = api_tbl.get::<LuaFunction>("nvim_tabpage_list_wins") else {
        return Vec::new();
    };
    list_wins.call::<Vec<i64>>(0).unwrap_or_default()
}

fn find_editor_target(lua: &Lua) -> Option<ResolvedTarget> {
    let api = nvim::api(lua).ok()?;
    let last_buf = nvim::state_ref::<DockState>(lua).ok()?.last_file_buf;
    let wins = tabpage_wins(lua);

    if let Some(target_buf) = last_buf {
        if api.buf_is_valid(target_buf).unwrap_or(false) {
            for &w in &wins {
                if api.win_get_buf(w).ok() == Some(target_buf) && is_editor_win(lua, w) {
                    return Some(ResolvedTarget {
                        win: w,
                        buf: target_buf,
                        from_fallback: true,
                    });
                }
            }
        }
    }

    for w in wins {
        if is_editor_win(lua, w) {
            if let Ok(b) = api.win_get_buf(w) {
                if let Ok(mut st) = nvim::state_mut::<DockState>(lua) {
                    st.last_file_buf = Some(b);
                }
                return Some(ResolvedTarget {
                    win: w,
                    buf: b,
                    from_fallback: true,
                });
            }
        }
    }
    None
}

fn resolve_target(lua: &Lua) -> LuaResult<ResolvedTarget> {
    let api = nvim::api(lua)?;
    let raw_win = api.get_current_win()?;
    let raw_buf = api.win_get_buf(raw_win)?;
    drop(api);

    if is_editor_win(lua, raw_win) {
        nvim::state_mut::<DockState>(lua)?.last_file_buf = Some(raw_buf);
        return Ok(ResolvedTarget {
            win: raw_win,
            buf: raw_buf,
            from_fallback: false,
        });
    }

    if let Some(target) = find_editor_target(lua) {
        return Ok(target);
    }

    Ok(ResolvedTarget {
        win: raw_win,
        buf: raw_buf,
        from_fallback: true,
    })
}

fn get_mode_code(lua: &Lua) -> String {
    let Ok(vim) = lua.globals().get::<LuaTable>("vim") else {
        return "n".to_string();
    };
    let Ok(api_tbl) = vim.get::<LuaTable>("api") else {
        return "n".to_string();
    };
    let Ok(get_mode) = api_tbl.get::<LuaFunction>("nvim_get_mode") else {
        return "n".to_string();
    };
    if let Ok(tbl) = get_mode.call::<LuaTable>(()) {
        if let Ok(mode) = tbl.get::<String>("mode") {
            return mode;
        }
    }
    "n".to_string()
}

fn get_file_label_and_suffix(lua: &Lua, buf: i64) -> LuaResult<FileMeta> {
    let api = nvim::api(lua)?;
    let raw_name = api.buf_get_name(buf).unwrap_or_default();
    let label = if raw_name.is_empty() {
        "[No Name]".to_string()
    } else {
        let vim: LuaTable = lua.globals().get("vim")?;
        let fn_tbl: LuaTable = vim.get("fn")?;
        let fnamemodify: LuaFunction = fn_tbl.get("fnamemodify")?;
        fnamemodify
            .call::<String>((raw_name.as_str(), ":~:."))
            .unwrap_or(raw_name)
    };

    let modified = api
        .get_buf_option_bool(lua, buf, "modified")
        .unwrap_or(false);
    let readonly = api
        .get_buf_option_bool(lua, buf, "readonly")
        .unwrap_or(false);
    let modifiable = api
        .get_buf_option_bool(lua, buf, "modifiable")
        .unwrap_or(true);

    let mut flags = Vec::with_capacity(2);
    if modified {
        flags.push("+");
    }
    if readonly || !modifiable {
        flags.push("RO");
    }
    let suffix = if flags.is_empty() {
        String::new()
    } else {
        format!(" {}", flags.join(" "))
    };
    Ok(FileMeta { label, suffix })
}

struct FileMeta {
    label: String,
    suffix: String,
}

struct DiagCounts {
    errors: i64,
    warnings: i64,
}

fn get_diagnostics(lua: &Lua, buf: i64) -> DiagCounts {
    let Ok(vim) = lua.globals().get::<LuaTable>("vim") else {
        return DiagCounts {
            errors: 0,
            warnings: 0,
        };
    };
    let Ok(diag_tbl) = vim.get::<LuaTable>("diagnostic") else {
        return DiagCounts {
            errors: 0,
            warnings: 0,
        };
    };
    let Ok(count_fn) = diag_tbl.get::<LuaFunction>("count") else {
        return DiagCounts {
            errors: 0,
            warnings: 0,
        };
    };
    let Ok(sev_tbl) = diag_tbl.get::<LuaTable>("severity") else {
        return DiagCounts {
            errors: 0,
            warnings: 0,
        };
    };
    let err_key: i64 = sev_tbl.get("ERROR").unwrap_or(1);
    let warn_key: i64 = sev_tbl.get("WARN").unwrap_or(2);
    let Ok(counts) = count_fn.call::<LuaTable>(buf) else {
        return DiagCounts {
            errors: 0,
            warnings: 0,
        };
    };
    DiagCounts {
        errors: counts.get(err_key).unwrap_or(0),
        warnings: counts.get(warn_key).unwrap_or(0),
    }
}

fn get_cursor_text(lua: &Lua, win: i64, buf: i64) -> String {
    let Ok(api) = nvim::api(lua) else {
        return "1:1 100%".to_string();
    };
    let pos = api
        .win_get_cursor(win)
        .unwrap_or(nvim::CursorPos { row: 1, col: 0 });
    let total = api.buf_line_count(buf).unwrap_or(1).max(1);
    let pct = (pos.row * 100) / total;
    format!("{}:{} {}%", pos.row, pos.col + 1, pct)
}

fn read_layout_config(lua: &Lua) -> LuaResult<DockLayoutConfig> {
    let settings = DockPlugin::settings(lua);
    let columns = nvim::api(lua)?.get_global_int(lua, "columns").unwrap_or(80);
    // Reserve ~45 columns for mode, branch, diagnostics, filetype, cursor, and action buttons.
    let max_file_i64 = (columns - 45).max(16);
    let max_file_chars = usize::try_from(max_file_i64).unwrap_or(35);

    Ok(DockLayoutConfig {
        left_items: settings.get(keys::LEFT_ITEMS),
        info_left_items: settings.get(keys::INFO_LEFT_ITEMS),
        info_right_items: settings.get(keys::INFO_RIGHT_ITEMS),
        right_items: settings.get(keys::RIGHT_ITEMS),
        nerd_font: settings.get(keys::NERD_FONT),
        separator: settings.get(keys::SEPARATOR),
        max_file_chars,
    })
}

fn collect_active_actions(lua: &Lua) -> Vec<String> {
    let mut active = Vec::new();
    if let Ok(Some(tree_tbl)) = require_core_module(lua, "tree") {
        if let Ok(width_fn) = tree_tbl.get::<LuaFunction>("width") {
            if width_fn.call::<i64>(()).unwrap_or(0) > 0 {
                active.push("tree".to_string());
            }
        }
    }
    if let Ok(api) = nvim::api(lua) {
        let has_term = tabpage_wins(lua).into_iter().any(|w| {
            api.win_get_buf(w).ok().is_some_and(|b| {
                api.get_buf_option_str(lua, b, "buftype")
                    .unwrap_or_default()
                    == "terminal"
            })
        });
        if has_term {
            active.push("terminal".to_string());
        }
    }
    active
}

fn render_inner(lua: &Lua) -> LuaResult<String> {
    let target = resolve_target(lua)?;
    let cfg = read_layout_config(lua)?;
    let file_meta = get_file_label_and_suffix(lua, target.buf)?;
    let diag = get_diagnostics(lua, target.buf);
    let filetype = nvim::api(lua)?
        .get_buf_option_str(lua, target.buf, "filetype")
        .unwrap_or_default();
    let mode = if target.from_fallback {
        "n".to_string()
    } else {
        get_mode_code(lua)
    };
    let branch = nvim::state_ref::<DockState>(lua)?.cached_branch.clone();
    let cursor_text = get_cursor_text(lua, target.win, target.buf);
    let active_actions = collect_active_actions(lua);

    let data = DockRenderData {
        mode,
        branch,
        file_label: file_meta.label,
        file_suffix: file_meta.suffix,
        errors: diag.errors,
        warnings: diag.warnings,
        filetype,
        cursor_text,
        active_actions,
    };
    Ok(compose_dock(&data, &cfg))
}

fn invoke_plugin_fn(lua: &Lua, plugin_name: &str, fn_name: &str) -> LuaResult<()> {
    if let Some(tbl) = require_core_module(lua, plugin_name)? {
        if let Ok(f) = tbl.get::<LuaFunction>(fn_name) {
            let _ = f.call::<()>(());
        }
    }
    Ok(())
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<DockState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    define_highlights(lua)?;

    let api = nvim::api(lua)?;
    api.set_global_option(lua, "laststatus", 3)?;
    api.set_global_option(lua, "showmode", false)?;
    api.set_global_option(
        lua,
        "statusline",
        "%!v:lua.require'nvim_core'.dock.render()",
    )?;

    let augroup = api.create_augroup(lua, "NvimCoreDock", true)?;

    let branch_opts = lua.create_table_with_capacity(0, 2)?;
    branch_opts.set("group", augroup)?;
    branch_opts.set(
        "callback",
        lua.create_function(|lua, ()| refresh_branch(lua))?,
    )?;
    for event in ["VimEnter", "DirChanged", "FocusGained", "BufWritePost"] {
        api.create_autocmd(event, &branch_opts)?;
    }

    let redraw_opts = lua.create_table_with_capacity(0, 2)?;
    redraw_opts.set("group", augroup)?;
    redraw_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            let _ = nvim::api(lua)?.cmd("redrawstatus");
            Ok(())
        })?,
    )?;
    for event in ["BufEnter", "WinEnter", "TermOpen"] {
        api.create_autocmd(event, &redraw_opts)?;
    }

    let hl_opts = lua.create_table_with_capacity(0, 2)?;
    hl_opts.set("group", augroup)?;
    hl_opts.set(
        "callback",
        lua.create_function(|lua, ()| define_highlights(lua))?,
    )?;
    api.create_autocmd("ColorScheme", &hl_opts)?;

    drop(api);
    let _ = refresh_branch(lua);
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    tbl.set("render", lua.create_function(|lua, ()| render_inner(lua))?)?;
    tbl.set(
        "refresh_branch",
        lua.create_function(|lua, ()| refresh_branch(lua))?,
    )?;
    tbl.set(
        "click_tree",
        lua.create_function(|lua, ()| invoke_plugin_fn(lua, "tree", "toggle"))?,
    )?;
    tbl.set(
        "click_terminal",
        lua.create_function(|lua, ()| invoke_plugin_fn(lua, "terminal", "toggle"))?,
    )?;
    tbl.set(
        "click_finder",
        lua.create_function(|lua, ()| invoke_plugin_fn(lua, "finder", "find_files"))?,
    )?;
    tbl.set(
        "click_scratch",
        lua.create_function(|lua, ()| invoke_plugin_fn(lua, "scratch", "toggle_list"))?,
    )?;
    tbl.set(
        "click_settings",
        lua.create_function(|lua, ()| invoke_plugin_fn(lua, "settings_ui", "toggle"))?,
    )?;
    Ok(tbl)
}
