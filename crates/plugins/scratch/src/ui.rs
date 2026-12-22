//! Persistent scratch file manager UI implemented in Rust via `crate::nvim::NvimApi`.

use std::path::Path;

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    builder::{MountedView, View, ViewLayout},
    components::{MenuOpts, PreviewOpts},
    layout::{Size, WinRect},
    renderer::PaneView,
};

use crate::{ScratchFile, ScratchPlugin};

const CUSTOM_CHOICE: &str = "+ Custom...";
const PANE_LIST: &str = "list";
const PANE_PREVIEW: &str = "preview";

struct ScratchState {
    view: Option<MountedView>,
    files: Vec<ScratchFile>,
    closing: bool,
}

impl Default for ScratchState {
    fn default() -> Self {
        Self {
            view: None,
            files: Vec::new(),
            closing: false,
        }
    }
}

fn compute_area(lua: &Lua) -> LuaResult<WinRect> {
    let api = nvim::api(lua)?;
    let ui_w = api.get_global_int(lua, "columns")?;
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    let ui_h = (lines - cmdheight - 1).max(10);
    let area = WinRect::centered(ui_w, ui_h, 0.8, 0.7);
    Ok(WinRect {
        row: area.row,
        col: area.col,
        width: area.width.max(40),
        height: area.height.max(10),
    })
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
    // safe: byte count displayed as human-readable size.
    if bytes >= 1024 * 1024 {
        format!("{:.1}M", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1}K", bytes as f64 / 1024.0)
    } else {
        format!("{bytes}B")
    }
}

fn effective_file_types(lua: &Lua) -> Vec<String> {
    let settings = ScratchPlugin::settings(lua);
    let types: Vec<String> = settings
        .get(crate::keys::FILE_TYPES)
        .into_iter()
        .filter(|v| !v.trim().is_empty())
        .collect();
    if !types.is_empty() {
        return types;
    }
    vec![settings.get(crate::keys::DEFAULT_EXT)]
}

fn effective_preview_lines(lua: &Lua) -> usize {
    let n = ScratchPlugin::settings(lua).get(crate::keys::PREVIEW_LINES);
    // safe: clamped to 20..=500 before casting to usize.
    if n >= 20 { (n.min(500)) as usize } else { 200 }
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
    ScratchPlugin::settings(lua).set(crate::keys::FILE_TYPES, current, true)
}

fn mounted_view(lua: &Lua) -> Option<MountedView> {
    let st = nvim::state_ref::<ScratchState>(lua).ok()?;
    let view = st.view.clone()?;
    drop(st);
    view.is_open(lua).then_some(view)
}

fn current_file(lua: &Lua) -> LuaResult<Option<ScratchFile>> {
    let Some(view) = mounted_view(lua) else {
        return Ok(None);
    };
    let Some(menu) = view.menu(PANE_LIST) else {
        return Ok(None);
    };
    let row = menu.selected_row(lua)?;
    let st = nvim::state_ref::<ScratchState>(lua)?;
    Ok(row
        .checked_sub(1)
        .and_then(|idx| st.files.get(idx).cloned()))
}

fn render_preview(lua: &Lua) -> LuaResult<()> {
    let Some(view) = mounted_view(lua) else {
        return Ok(());
    };
    let Some(preview) = view.preview(PANE_PREVIEW) else {
        return Ok(());
    };

    let Some(file) = current_file(lua)? else {
        let pane = PaneView::from_lines(vec![
            StyledLine::styled("No scratch file selected.", "Comment"),
            StyledLine::empty(),
            StyledLine::styled("Press n to create one.", "Comment"),
        ])
        .with_filetype("");
        return preview.set_view(lua, &pane);
    };

    match crate::read_preview(&file.path, effective_preview_lines(lua)) {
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
        Ok(lines) if lines.is_empty() => preview.set_message(lua, "(empty file)", "Comment"),
        Ok(lines) => {
            let ft = nvim::api(lua)?.detect_filetype(lua, &file.path)?;
            preview.set_text(lua, lines, Some(ft))
        }
    }
}

fn render_list(lua: &Lua, preserve_cursor: bool) -> LuaResult<()> {
    let Some(view) = mounted_view(lua) else {
        return Ok(());
    };
    let Some(menu) = view.menu(PANE_LIST) else {
        return Ok(());
    };
    let prev_row = if preserve_cursor {
        menu.selected_row(lua)?
    } else {
        1
    };

    let dir = scratch_dir(lua)?;
    let files = crate::list_files(&dir);

    if files.is_empty() {
        nvim::state_mut::<ScratchState>(lua)?.files.clear();
        menu.set_items(
            lua,
            vec![StyledLine::styled(
                "(no scratch files yet - press n to create)",
                "Comment",
            )],
            None,
        )?;
        return render_preview(lua);
    }

    let mut lines = Vec::with_capacity(files.len());
    for file in &files {
        let meta = format!(
            "{}  {}",
            format_size(file.size),
            format_mtime(lua, file.modified_secs)
        );
        lines.push(StyledLine::plain(format!(" {:<24}  ", file.name)).push_styled(meta, "Comment"));
    }

    nvim::state_mut::<ScratchState>(lua)?.files = files;

    menu.set_items(lua, lines, Some(prev_row))?;
    render_preview(lua)
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    let view = {
        let mut st = nvim::state_mut::<ScratchState>(lua)?;
        if st.closing {
            return Ok(());
        }
        st.closing = true;
        st.files.clear();
        st.view.take()
    };
    if let Some(v) = view {
        v.close(lua)?;
    }
    nvim::state_mut::<ScratchState>(lua)?.closing = false;
    Ok(())
}

fn create_with_ext_inner(
    lua: &Lua,
    name: &str,
    ext: &str,
    remember: bool,
) -> LuaResult<Option<String>> {
    let safe_ext = match crate::normalize_ext(ext) {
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
    match crate::create_file_with_date(&dir, name, &safe_ext, &today) {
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
                match crate::normalize_ext(&raw) {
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
        if let Err(err) = crate::delete_file(&dir, &target) {
            nvim::api(lua)?.notify_warn(&format!("nvim_core: {err}"))?;
            return Ok(());
        }
        render_list(lua, true)
    })?;
    nvim::api(lua)?.ui_select(vec!["No".into(), "Yes".into()], &opts, cb)
}

fn open_list_inner(lua: &Lua) -> LuaResult<()> {
    if let Some(view) = mounted_view(lua) {
        if let Some(menu) = view.menu(PANE_LIST) {
            menu.focus(lua)?;
        }
        return render_list(lua, true);
    }

    let view = ViewLayout::horizontal(2)
        .child(
            Size::Percent(0.42),
            View::menu(
                PANE_LIST,
                MenuOpts::default().with_title("Scratch Files").focus(true),
            ),
        )
        .child(
            Size::Fill,
            View::preview(PANE_PREVIEW, PreviewOpts::default().with_title("Preview")),
        )
        .mount(
            lua,
            "NvimCoreScratch",
            compute_area,
            lua.create_function(|lua, ()| close_inner(lua))?,
        )?;

    if let Some(menu) = view.menu(PANE_LIST) {
        menu.bind_keymap(
            lua,
            "n",
            "q",
            lua.create_function(|lua, ()| close_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "<Esc>",
            lua.create_function(|lua, ()| close_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "<CR>",
            lua.create_function(|lua, ()| open_selected_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "n",
            lua.create_function(|lua, ()| new_file_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "d",
            lua.create_function(|lua, ()| delete_selected_inner(lua))?,
        )?;
        menu.bind_keymap(
            lua,
            "n",
            "R",
            lua.create_function(|lua, ()| render_list(lua, true))?,
        )?;

        let cursor_opts = lua.create_table_with_capacity(0, 3)?;
        cursor_opts.set("group", view.augroup)?;
        cursor_opts.set("buffer", menu.popup().buf)?;
        cursor_opts.set(
            "callback",
            lua.create_function(|lua, ()| render_preview(lua))?,
        )?;
        nvim::api(lua)?.create_autocmd("CursorMoved", &cursor_opts)?;
        menu.focus(lua)?;
    }

    nvim::state_mut::<ScratchState>(lua)?.view = Some(view);
    render_list(lua, false)
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;

    // Low-level APIs kept for direct callers and tests.
    tbl.set(
        "normalize_ext",
        lua.create_function(|_, ext: String| {
            crate::normalize_ext(&ext).map_err(LuaError::runtime)
        })?,
    )?;

    tbl.set(
        "create",
        lua.create_function(
            |_, (dir, name, ext, date): (String, String, String, Option<String>)| match date {
                Some(d) => {
                    crate::create_file_with_date(&dir, &name, &ext, &d).map_err(LuaError::runtime)
                }
                None => crate::create_file(&dir, &name, &ext).map_err(LuaError::runtime),
            },
        )?,
    )?;

    tbl.set(
        "list",
        lua.create_function(|lua, dir: String| {
            let files = crate::list_files(&dir);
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
            let lines = crate::read_preview(&path, max_lines).map_err(LuaError::runtime)?;
            lua.create_sequence_from(lines)
        })?,
    )?;

    tbl.set(
        "delete",
        lua.create_function(|_, (dir, target): (String, String)| {
            crate::delete_file(&dir, &target).map_err(LuaError::runtime)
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
            if mounted_view(lua).is_some() {
                close_inner(lua)
            } else {
                open_list_inner(lua)
            }
        })?,
    )?;

    Ok(tbl)
}
