//! Buffer extmark highlights, navigation, and paginated workspace list for `todo`.

use std::{cell::RefCell, path::Path, rc::Rc};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::components::{PagedList, PagedListOpts, Toast, truncate_ellipsis};

use crate::{
    TodoPlugin,
    core::{scan_line, scan_workspace},
};

const MAX_BUF_LINES: i64 = 10_000;
const MAX_WORKSPACE_FILES: usize = 2_000;

#[derive(Default)]
struct TodoState {
    ns: Option<i64>,
    setup_done: bool,
}

fn ensure_namespace(lua: &Lua) -> LuaResult<i64> {
    if let Some(ns) = nvim::state_ref::<TodoState>(lua)?.ns {
        return Ok(ns);
    }
    let ns = nvim::api(lua)?.create_namespace("nvim_core_todo")?;
    nvim::state_mut::<TodoState>(lua)?.ns = Some(ns);
    Ok(ns)
}

fn define_highlights(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let defs: &[(&str, &str)] = &[
        ("NvimCoreTodoFix", "#f7768e"),
        ("NvimCoreTodoTodo", "#7aa2f7"),
        ("NvimCoreTodoHack", "#e0af68"),
        ("NvimCoreTodoNote", "#1abc9c"),
        ("NvimCoreTodoPerf", "#bb9af7"),
    ];
    for &(group, bg) in defs {
        let spec = lua.create_table_with_capacity(0, 3)?;
        spec.set("fg", "#1a1b26")?;
        spec.set("bg", bg)?;
        spec.set("bold", true)?;
        let _ = api.set_hl(0, group, &spec);
    }
    Ok(())
}

pub fn refresh_buf(lua: &Lua, buf: i64) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf)? {
        return Ok(());
    }
    let ns = ensure_namespace(lua)?;
    api.buf_clear_namespace(buf, ns, 0, -1)?;

    if !TodoPlugin::settings(lua).get(crate::keys::ENABLED) {
        return Ok(());
    }
    let buftype = api
        .get_buf_option_str(lua, buf, "buftype")
        .unwrap_or_default();
    if !buftype.is_empty() {
        return Ok(());
    }
    let line_count = api.buf_line_count(buf)?;
    if line_count <= 0 || line_count > MAX_BUF_LINES {
        return Ok(());
    }

    let lines = api.buf_get_lines(buf, 0, line_count, false)?;
    for (idx, line) in lines.iter().enumerate() {
        let Ok(row) = i64::try_from(idx) else {
            break;
        };
        for m in scan_line(line) {
            let (Ok(c0), Ok(c1)) = (i64::try_from(m.col_start), i64::try_from(m.col_end)) else {
                continue;
            };
            let _ = api.buf_set_extmark(lua, buf, ns, row, c0, c1, m.kind.hl_group());
        }
    }
    Ok(())
}

pub fn refresh_all(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let bufs = api.list_bufs()?;
    drop(api);
    for buf in bufs {
        let valid = nvim::api(lua)?.buf_is_valid(buf).unwrap_or(false);
        if valid {
            refresh_buf(lua, buf)?;
        }
    }
    Ok(())
}

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    let cur = TodoPlugin::settings(lua).get(crate::keys::ENABLED);
    nvim_sdk::settings::set_value(
        lua,
        crate::PLUGIN_ID,
        crate::keys::ENABLED.key,
        nvim_core_types::settings::SettingValue::Bool(!cur),
        true,
    )?;
    refresh_all(lua)?;
    Toast::info(
        lua,
        if !cur {
            "TODO highlights enabled"
        } else {
            "TODO highlights disabled"
        },
    )
}

fn jump_relative(lua: &Lua, forward: bool) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let win = api.get_current_win()?;
    let cur_row = usize::try_from(api.win_get_cursor(win)?.row)
        .unwrap_or(1)
        .max(1);
    let line_count = api.buf_line_count(buf)?;
    if line_count <= 0 || line_count > MAX_BUF_LINES {
        return Toast::info(lua, "No TODO comments in buffer");
    }
    let lines = api.buf_get_lines(buf, 0, line_count, false)?;
    let mut positions: Vec<(usize, usize)> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        for m in scan_line(line) {
            positions.push((idx + 1, m.col_start));
        }
    }
    if positions.is_empty() {
        return Toast::info(lua, "No TODO comments in buffer");
    }

    let target = if forward {
        positions
            .iter()
            .find(|&&(row, _)| row > cur_row)
            .copied()
            .unwrap_or(positions[0])
    } else {
        positions
            .iter()
            .rev()
            .find(|&&(row, _)| row < cur_row)
            .copied()
            .unwrap_or(positions[positions.len() - 1])
    };

    let row_i64 = i64::try_from(target.0).unwrap_or(1).max(1);
    let col_i64 = i64::try_from(target.1).unwrap_or(0).max(0);
    api.win_set_cursor(lua, win, row_i64, col_i64)
}

pub fn next_todo(lua: &Lua) -> LuaResult<()> {
    jump_relative(lua, true)
}

pub fn prev_todo(lua: &Lua) -> LuaResult<()> {
    jump_relative(lua, false)
}

pub fn open_list(lua: &Lua) -> LuaResult<()> {
    let cwd = nvim::api(lua)?.getcwd()?;
    let items = scan_workspace(Path::new(&cwd), MAX_WORKSPACE_FILES);
    if items.is_empty() {
        return Toast::info(lua, "No TODO comments found in workspace");
    }

    let total = items.len();
    let entries = Rc::new(RefCell::new(items));
    let entries_render = Rc::clone(&entries);
    let list = PagedList::open(
        lua,
        PagedListOpts::default()
            .with_title(format!("TODO Comments ({total})"))
            .with_hints("j/k h/l  <CR> open  q esc ")
            .with_namespace("nvim_core_todo_list"),
        total,
        move |idx, selected, width| {
            let guard = entries_render.borrow();
            let Some(item) = guard.get(idx) else {
                return StyledLine::plain("");
            };
            let loc = format!("{}:{}", item.rel_path, item.line);
            let loc_max = (width / 2).max(16);
            let loc_display = truncate_ellipsis(&loc, loc_max);
            let text_max = width
                .saturating_sub(14 + loc_display.chars().count())
                .max(8);
            let text_display = truncate_ellipsis(&item.text, text_max);
            StyledLine::empty()
                .push_styled(
                    if selected { " ▸ " } else { "   " },
                    if selected { "Title" } else { "Normal" },
                )
                .push_styled(item.kind.badge(), item.kind.hl_group())
                .push_plain("  ")
                .push_styled(loc_display, "Comment")
                .push_plain("  ")
                .push_styled(text_display, if selected { "Title" } else { "Normal" })
        },
    )?;

    let list_open = list.clone();
    let entries_open = Rc::clone(&entries);
    list.bind_action(
        lua,
        "<CR>",
        lua.create_function(move |lua, ()| {
            let Some(idx) = list_open.selected_index() else {
                return Ok(());
            };
            let target = entries_open.borrow().get(idx).cloned();
            list_open.close(lua)?;
            if let Some(item) = target {
                let api = nvim::api(lua)?;
                let path_str = item.path.to_string_lossy();
                let escaped = api.fnameescape(&path_str)?;
                api.cmd(&format!("edit {escaped}"))?;
                let win = api.get_current_win()?;
                let row_i64 = i64::try_from(item.line).unwrap_or(1).max(1);
                let col_i64 = i64::try_from(item.col).unwrap_or(0).max(0);
                api.win_set_cursor(lua, win, row_i64, col_i64)?;
            }
            Ok(())
        })?,
    )?;
    Ok(())
}

pub fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<TodoState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    define_highlights(lua)?;
    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreTodo", true)?;

    let buf_opts = lua.create_table_with_capacity(0, 2)?;
    buf_opts.set("group", group)?;
    buf_opts.set(
        "callback",
        lua.create_function(|lua, ev: LuaTable| {
            let buf: i64 = ev.get("buf").unwrap_or(0);
            if buf > 0 {
                let _ = refresh_buf(lua, buf);
            }
            Ok(())
        })?,
    )?;
    for event in ["BufEnter", "BufWritePost", "TextChanged", "TextChangedI"] {
        api.create_autocmd(event, &buf_opts)?;
    }

    let hl_opts = lua.create_table_with_capacity(0, 2)?;
    hl_opts.set("group", group)?;
    hl_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            define_highlights(lua)?;
            refresh_all(lua)
        })?,
    )?;
    api.create_autocmd("ColorScheme", &hl_opts)?;

    let settings_opts = lua.create_table_with_capacity(0, 3)?;
    settings_opts.set("group", group)?;
    settings_opts.set("pattern", "NvimCoreSettingsChanged_todo")?;
    settings_opts.set("callback", lua.create_function(|lua, ()| refresh_all(lua))?)?;
    api.create_autocmd("User", &settings_opts)?;

    let cur_buf = api.get_current_buf()?;
    drop(api);
    let _ = refresh_buf(lua, cur_buf);
    Ok(())
}
