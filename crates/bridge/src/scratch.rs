//! Persistent scratch file manager UI implemented in Rust via `crate::nvim::NvimApi`.

use std::path::Path;

use mlua::prelude::*;
use nvim_scratch::ScratchFile;

use crate::{nvim, split_float};

const CUSTOM_CHOICE: &str = "+ Custom...";

struct ScratchState {
    ui: Option<LuaTable>,
    files: Vec<ScratchFile>,
}

impl Default for ScratchState {
    fn default() -> Self {
        Self {
            ui: None,
            files: Vec::new(),
        }
    }
}

fn ensure_state(lua: &Lua) {
    if lua.app_data_ref::<ScratchState>().is_none() {
        lua.set_app_data(ScratchState::default());
    }
}

fn setting_get(lua: &Lua, key: &str) -> LuaResult<LuaValue> {
    let require: LuaFunction = lua.globals().get("require")?;
    let settings: LuaTable = require.call("config.settings")?;
    let get: LuaFunction = settings.get("get")?;
    get.call(("scratch", key))
}

fn setting_set(lua: &Lua, key: &str, value: LuaValue) -> LuaResult<()> {
    let require: LuaFunction = lua.globals().get("require")?;
    let settings: LuaTable = require.call("config.settings")?;
    let set: LuaFunction = settings.get("set")?;
    set.call(("scratch", key, value))
}

fn scratch_dir(lua: &Lua) -> LuaResult<String> {
    let data = nvim::api(lua)?.stdpath("data")?;
    Ok(Path::new(&data)
        .join("nvim_core")
        .join("scratch")
        .to_string_lossy()
        .to_string())
}

fn today_local(lua: &Lua) -> LuaResult<String> {
    let os: LuaTable = lua.globals().get("os")?;
    let date: LuaFunction = os.get("date")?;
    date.call("%Y%m%d")
}

fn format_mtime(lua: &Lua, secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    let res: LuaResult<String> = (|| {
        let os: LuaTable = lua.globals().get("os")?;
        let date: LuaFunction = os.get("date")?;
        date.call(("%Y-%m-%d %H:%M", secs))
    })();
    res.unwrap_or_default()
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1}M", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1}K", bytes as f64 / 1024.0)
    } else {
        format!("{bytes}B")
    }
}

fn effective_file_types(lua: &Lua) -> Vec<String> {
    if let Ok(LuaValue::Table(tbl)) = setting_get(lua, "file_types") {
        let mut out = Vec::new();
        for val in tbl.sequence_values::<String>().flatten() {
            if !val.trim().is_empty() {
                out.push(val);
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    let fallback = match setting_get(lua, "default_ext") {
        Ok(LuaValue::String(s)) => s
            .to_str()
            .map(|v| v.to_string())
            .unwrap_or_else(|_| "md".into()),
        _ => "md".into(),
    };
    vec![fallback]
}

fn effective_preview_lines(lua: &Lua) -> usize {
    match setting_get(lua, "preview_lines") {
        Ok(LuaValue::Integer(n)) if n >= 20 => (n.min(500)) as usize,
        Ok(LuaValue::Number(n)) if n >= 20.0 => (n.floor() as usize).min(500),
        _ => 200,
    }
}

fn remember_file_type(lua: &Lua, ext: &str) -> LuaResult<()> {
    let mut current = effective_file_types(lua);
    if current
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(ext))
    {
        return Ok(());
    }
    current.push(ext.to_string());
    let seq = lua.create_sequence_from(current)?;
    setting_set(lua, "file_types", LuaValue::Table(seq))
}

fn ui_is_open(lua: &Lua) -> bool {
    ensure_state(lua);
    let ui_opt = lua
        .app_data_ref::<ScratchState>()
        .expect("ScratchState present")
        .ui
        .clone();
    let Some(ui) = ui_opt else {
        return false;
    };
    ui.get::<LuaFunction>("is_open")
        .and_then(|f| f.call::<bool>(()))
        .unwrap_or(false)
}

fn make_hl(lua: &Lua, line: i64, col_start: i64, col_end: i64, group: &str) -> LuaResult<LuaTable> {
    let hl = lua.create_table_with_capacity(0, 4)?;
    hl.set("line", line)?;
    hl.set("col_start", col_start)?;
    hl.set("col_end", col_end)?;
    hl.set("group", group)?;
    Ok(hl)
}

fn set_pane_lines(
    ui: &LuaTable,
    side: &str,
    lines: Vec<String>,
    hls: Option<LuaTable>,
) -> LuaResult<()> {
    let set_lines: LuaFunction = ui.get("set_lines")?;
    set_lines.call((side, lines, hls))
}

fn current_file(lua: &Lua) -> LuaResult<Option<ScratchFile>> {
    if !ui_is_open(lua) {
        return Ok(None);
    }
    let ui = lua
        .app_data_ref::<ScratchState>()
        .expect("ScratchState present")
        .ui
        .clone()
        .expect("open");
    let left_win: i64 = ui.get("left_win")?;
    let (line, _) = nvim::api(lua)?.win_get_cursor(left_win)?;
    let st = lua
        .app_data_ref::<ScratchState>()
        .expect("ScratchState present");
    Ok(st.files.get((line - 1).max(0) as usize).cloned())
}

fn render_preview(lua: &Lua) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }
    let ui = lua
        .app_data_ref::<ScratchState>()
        .expect("ScratchState present")
        .ui
        .clone()
        .expect("open");
    let right_buf: i64 = ui.get("right_buf")?;

    let Some(file) = current_file(lua)? else {
        let msg1 = "No scratch file selected.";
        let msg2 = "Press n to create one.";
        nvim::api(lua)?.set_buf_option(lua, right_buf, "filetype", "")?;
        let hls = lua.create_sequence_from([
            make_hl(lua, 0, 0, msg1.len() as i64, "Comment")?,
            make_hl(lua, 2, 0, msg2.len() as i64, "Comment")?,
        ])?;
        return set_pane_lines(
            &ui,
            "right",
            vec![msg1.to_string(), String::new(), msg2.to_string()],
            Some(hls),
        );
    };

    match nvim_scratch::read_preview(&file.path, effective_preview_lines(lua)) {
        Err(err) => {
            let err_lines: Vec<String> = format!("Preview error: {err}")
                .lines()
                .map(ToString::to_string)
                .collect();
            let first_len = err_lines.first().map_or(0, |s| s.len()) as i64;
            nvim::api(lua)?.set_buf_option(lua, right_buf, "filetype", "")?;
            let hls =
                lua.create_sequence_from([make_hl(lua, 0, 0, first_len, "DiagnosticError")?])?;
            set_pane_lines(&ui, "right", err_lines, Some(hls))
        }
        Ok(lines) if lines.is_empty() => {
            let msg = "(empty file)";
            nvim::api(lua)?.set_buf_option(lua, right_buf, "filetype", "")?;
            let hls =
                lua.create_sequence_from([make_hl(lua, 0, 0, msg.len() as i64, "Comment")?])?;
            set_pane_lines(&ui, "right", vec![msg.to_string()], Some(hls))
        }
        Ok(lines) => {
            set_pane_lines(&ui, "right", lines, None)?;
            let api = nvim::api(lua)?;
            let ft = api.detect_filetype(lua, &file.path)?;
            api.set_buf_option(lua, right_buf, "filetype", ft)
        }
    }
}

fn render_list(lua: &Lua, preserve_cursor: bool) -> LuaResult<()> {
    if !ui_is_open(lua) {
        return Ok(());
    }
    let ui = lua
        .app_data_ref::<ScratchState>()
        .expect("ScratchState present")
        .ui
        .clone()
        .expect("open");
    let left_win: i64 = ui.get("left_win")?;
    let prev_line = if preserve_cursor {
        nvim::api(lua)?.win_get_cursor(left_win)?.0
    } else {
        1
    };

    let dir = scratch_dir(lua)?;
    let files = nvim_scratch::list_files(&dir);
    let file_count = files.len();

    if files.is_empty() {
        lua.app_data_mut::<ScratchState>()
            .expect("ScratchState present")
            .files
            .clear();
        let msg = "(no scratch files yet - press n to create)";
        let hls = lua.create_sequence_from([make_hl(lua, 0, 0, msg.len() as i64, "Comment")?])?;
        set_pane_lines(&ui, "left", vec![msg.to_string()], Some(hls))?;
        return render_preview(lua);
    }

    let mut lines = Vec::with_capacity(file_count);
    let hls = lua.create_table()?;
    for (idx, file) in files.iter().enumerate() {
        let meta = format!(
            "{}  {}",
            format_size(file.size),
            format_mtime(lua, file.modified_secs)
        );
        let line = format!(" {:<24}  {}", file.name, meta);
        let meta_start = (line.len() - meta.len()) as i64;
        hls.set(
            idx + 1,
            make_hl(lua, idx as i64, meta_start, line.len() as i64, "Comment")?,
        )?;
        lines.push(line);
    }

    lua.app_data_mut::<ScratchState>()
        .expect("ScratchState present")
        .files = files;

    set_pane_lines(&ui, "left", lines, Some(hls))?;
    let target = prev_line.clamp(1, file_count as i64);
    nvim::api(lua)?.win_set_cursor(lua, left_win, target, 0)?;
    render_preview(lua)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    ensure_state(lua);
    let ui_opt = {
        let mut st = lua
            .app_data_mut::<ScratchState>()
            .expect("ScratchState present");
        st.files.clear();
        st.ui.take()
    };
    if let Some(ui) = ui_opt {
        if let Ok(close_fn) = ui.get::<LuaFunction>("close") {
            let _ = close_fn.call::<()>(());
        }
    }
    Ok(())
}

fn create_with_ext_inner(
    lua: &Lua,
    name: &str,
    ext: &str,
    remember: bool,
) -> LuaResult<Option<String>> {
    let safe_ext = match nvim_scratch::normalize_ext(ext) {
        Ok(e) => e,
        Err(err) => {
            nvim::api(lua)?.notify_warn(&format!("nvim_core: {err}"))?;
            return Ok(None);
        }
    };
    if remember {
        remember_file_type(lua, &safe_ext)?;
    }
    let dir = scratch_dir(lua)?;
    let today = today_local(lua)?;
    match nvim_scratch::create_file_with_date(&dir, name, &safe_ext, &today) {
        Ok(path) => Ok(Some(path)),
        Err(err) => {
            nvim::api(lua)?.notify_warn(&format!("nvim_core: {err}"))?;
            Ok(None)
        }
    }
}

fn prompt_filename_and_open(lua: &Lua, ext: String, remember: bool) -> LuaResult<()> {
    let today = today_local(lua)?;
    let opts = lua.create_table_with_capacity(0, 1)?;
    opts.set(
        "prompt",
        format!("Scratch name (blank = scratch-{today}-NNNNNN.{ext}): "),
    )?;
    let cb = lua.create_function(move |lua, input: Option<String>| {
        let Some(name) = input else {
            return Ok(());
        };
        if let Some(path) = create_with_ext_inner(lua, &name, &ext, remember)? {
            close_inner(lua)?;
            nvim::api(lua)?.open_in_editor(lua, &path, None, None)?;
        }
        Ok(())
    })?;
    nvim::api(lua)?.ui_input(&opts, cb)
}

fn new_file_inner(lua: &Lua) -> LuaResult<()> {
    let mut options = effective_file_types(lua);
    options.push(CUSTOM_CHOICE.to_string());

    let opts = lua.create_table_with_capacity(0, 1)?;
    opts.set("prompt", "Scratch file type:")?;
    let cb = lua.create_function(|lua, choice: Option<String>| {
        let Some(selected) = choice else {
            return Ok(());
        };
        if selected == CUSTOM_CHOICE {
            let input_opts = lua.create_table_with_capacity(0, 1)?;
            input_opts.set("prompt", "Custom extension (e.g. sql, py, sh): ")?;
            let ext_cb = lua.create_function(|lua, ext_input: Option<String>| {
                let Some(raw) = ext_input else {
                    return Ok(());
                };
                if raw.trim().is_empty() {
                    return Ok(());
                }
                match nvim_scratch::normalize_ext(&raw) {
                    Ok(safe_ext) => prompt_filename_and_open(lua, safe_ext, true),
                    Err(err) => nvim::api(lua)?.notify_warn(&format!("nvim_core: {err}")),
                }
            })?;
            nvim::api(lua)?.ui_input(&input_opts, ext_cb)
        } else {
            prompt_filename_and_open(lua, selected, false)
        }
    })?;
    nvim::api(lua)?.ui_select(options, &opts, cb)
}

fn open_selected_inner(lua: &Lua) -> LuaResult<()> {
    let Some(file) = current_file(lua)? else {
        return Ok(());
    };
    close_inner(lua)?;
    nvim::api(lua)?.open_in_editor(lua, &file.path, None, None)
}

fn delete_selected_inner(lua: &Lua) -> LuaResult<()> {
    let Some(file) = current_file(lua)? else {
        return Ok(());
    };
    let opts = lua.create_table_with_capacity(0, 1)?;
    opts.set("prompt", format!("Delete scratch file {}?", file.name))?;
    let target = file.path;
    let cb = lua.create_function(move |lua, choice: Option<String>| {
        if choice.as_deref() != Some("Yes") {
            return Ok(());
        }
        let dir = scratch_dir(lua)?;
        if let Err(err) = nvim_scratch::delete_file(&dir, &target) {
            nvim::api(lua)?.notify_warn(&format!("nvim_core: {err}"))?;
            return Ok(());
        }
        render_list(lua, true)
    })?;
    nvim::api(lua)?.ui_select(vec!["No".into(), "Yes".into()], &opts, cb)
}

fn open_list_inner(lua: &Lua) -> LuaResult<()> {
    if ui_is_open(lua) {
        let ui = lua
            .app_data_ref::<ScratchState>()
            .expect("ScratchState present")
            .ui
            .clone()
            .expect("open");
        let left_win: i64 = ui.get("left_win")?;
        nvim::api(lua)?.set_current_win(left_win)?;
        return render_list(lua, true);
    }

    let sf_opts = lua.create_table_with_capacity(0, 4)?;
    sf_opts.set("left_title", "Scratch Files")?;
    sf_opts.set("right_title", "Preview")?;
    sf_opts.set("left_ratio", 0.42)?;
    sf_opts.set(
        "on_close",
        lua.create_function(|lua, ()| {
            let mut st = lua
                .app_data_mut::<ScratchState>()
                .expect("ScratchState present");
            st.ui = None;
            st.files.clear();
            Ok(())
        })?,
    )?;

    let ui = split_float::open(lua, Some(sf_opts))?;
    let buf: i64 = ui.get("left_buf")?;

    {
        let api = nvim::api(lua)?;
        let map_opts = lua.create_table_with_capacity(0, 3)?;
        map_opts.set("buffer", buf)?;
        map_opts.set("nowait", true)?;
        map_opts.set("silent", true)?;

        api.keymap_set(
            "n",
            "q",
            lua.create_function(|lua, ()| close_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "<Esc>",
            lua.create_function(|lua, ()| close_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "<CR>",
            lua.create_function(|lua, ()| open_selected_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "n",
            lua.create_function(|lua, ()| new_file_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "d",
            lua.create_function(|lua, ()| delete_selected_inner(lua))?,
            &map_opts,
        )?;
        api.keymap_set(
            "n",
            "R",
            lua.create_function(|lua, ()| render_list(lua, true))?,
            &map_opts,
        )?;

        let cursor_opts = lua.create_table_with_capacity(0, 2)?;
        cursor_opts.set("buffer", buf)?;
        cursor_opts.set(
            "callback",
            lua.create_function(|lua, ()| render_preview(lua))?,
        )?;
        api.create_autocmd("CursorMoved", &cursor_opts)?;
    }

    lua.app_data_mut::<ScratchState>()
        .expect("ScratchState present")
        .ui = Some(ui);
    render_list(lua, false)
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;

    // Low-level APIs kept for direct callers and tests.
    tbl.set(
        "normalize_ext",
        lua.create_function(|_, ext: String| {
            nvim_scratch::normalize_ext(&ext).map_err(LuaError::runtime)
        })?,
    )?;

    tbl.set(
        "create",
        lua.create_function(
            |_, (dir, name, ext, date): (String, String, String, Option<String>)| match date {
                Some(d) => nvim_scratch::create_file_with_date(&dir, &name, &ext, &d)
                    .map_err(LuaError::runtime),
                None => nvim_scratch::create_file(&dir, &name, &ext).map_err(LuaError::runtime),
            },
        )?,
    )?;

    tbl.set(
        "list",
        lua.create_function(|lua, dir: String| {
            let files = nvim_scratch::list_files(&dir);
            let out = lua.create_table_with_capacity(files.len(), 0)?;
            for (idx, file) in files.into_iter().enumerate() {
                let row = lua.create_table_with_capacity(0, 4)?;
                row.set("path", file.path)?;
                row.set("name", file.name)?;
                row.set("size", file.size)?;
                row.set("modified_secs", file.modified_secs)?;
                out.set(idx + 1, row)?;
            }
            Ok(out)
        })?,
    )?;

    tbl.set(
        "preview",
        lua.create_function(|lua, (path, max_lines): (String, usize)| {
            let lines = nvim_scratch::read_preview(&path, max_lines).map_err(LuaError::runtime)?;
            lua.create_sequence_from(lines)
        })?,
    )?;

    tbl.set(
        "delete",
        lua.create_function(|_, (dir, target): (String, String)| {
            nvim_scratch::delete_file(&dir, &target).map_err(LuaError::runtime)
        })?,
    )?;

    // High-level UI & state APIs.
    tbl.set(
        "scratch_dir",
        lua.create_function(|lua, ()| scratch_dir(lua))?,
    )?;
    tbl.set(
        "create_with_ext",
        lua.create_function(
            |lua, (name, ext, remember): (Option<String>, String, Option<bool>)| {
                create_with_ext_inner(
                    lua,
                    name.as_deref().unwrap_or(""),
                    &ext,
                    remember.unwrap_or(false),
                )
            },
        )?,
    )?;
    tbl.set(
        "new_file",
        lua.create_function(|lua, ()| new_file_inner(lua))?,
    )?;
    tbl.set(
        "open_selected",
        lua.create_function(|lua, ()| open_selected_inner(lua))?,
    )?;
    tbl.set(
        "delete_selected",
        lua.create_function(|lua, ()| delete_selected_inner(lua))?,
    )?;
    tbl.set("close", lua.create_function(|lua, ()| close_inner(lua))?)?;
    tbl.set(
        "open_list",
        lua.create_function(|lua, ()| open_list_inner(lua))?,
    )?;
    tbl.set(
        "toggle_list",
        lua.create_function(|lua, ()| {
            if ui_is_open(lua) {
                close_inner(lua)
            } else {
                open_list_inner(lua)
            }
        })?,
    )?;

    Ok(tbl)
}
