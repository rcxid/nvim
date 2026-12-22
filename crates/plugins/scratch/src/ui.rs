//! Persistent scratch file manager UI implemented in Rust via `crate::nvim::NvimApi`.

use std::path::Path;

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    builder::{MountedView, View, ViewLayout},
    components::{Confirm, ConfirmOpts, InputOpts, MenuOpts, PreviewOpts, Toast},
    layout::{Size, WinRect},
    renderer::PaneView,
};

use crate::{ScratchFile, ScratchPlugin};

const PANE_LIST: &str = "list";
const PANE_PREVIEW: &str = "preview";
const NEW_INPUT: &str = "new_input";
const NEW_TYPES: &str = "new_types";
const NEW_RESULT: &str = "new_result";

#[derive(Debug, Clone)]
enum TypeOption {
    Existing(String),
    Custom(String),
}

impl TypeOption {
    fn ext(&self) -> &str {
        match self {
            Self::Existing(ext) | Self::Custom(ext) => ext,
        }
    }

    fn is_custom(&self) -> bool {
        matches!(self, Self::Custom(_))
    }
}

struct NewScratchState {
    view: Option<MountedView>,
    options: Vec<TypeOption>,
    selected: usize,
    error: Option<String>,
    closing: bool,
}

impl Default for NewScratchState {
    fn default() -> Self {
        Self {
            view: None,
            options: Vec::new(),
            selected: 1,
            error: None,
            closing: false,
        }
    }
}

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
            Toast::error(lua, &err)?;
            return Ok(None);
        }
    };
    if remember {
        remember_file_type(lua, &safe_ext)?;
    }
    let dir = scratch_dir(lua)?;
    let today = today_local(lua)?;
    match crate::create_file_with_date(&dir, name, &safe_ext, &today) {
        Ok(path) => {
            let file_name = Path::new(&path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&path);
            let _ = Toast::success(lua, &format!("Created {file_name}"));
            Ok(Some(path))
        }
        Err(err) => {
            Toast::error(lua, &err)?;
            Ok(None)
        }
    }
}

fn compute_new_area(lua: &Lua) -> LuaResult<WinRect> {
    let api = nvim::api(lua)?;
    let ui_w = api.get_global_int(lua, "columns")?;
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    let ui_h = (lines - cmdheight - 1).max(10);
    let width = 56.min((ui_w - 4).max(30));
    let height = 16.min((ui_h - 4).max(10));
    Ok(WinRect {
        row: ((ui_h - height) / 2).max(0),
        col: ((ui_w - width) / 2).max(0),
        width,
        height,
    })
}

fn new_mounted_view(lua: &Lua) -> Option<MountedView> {
    let st = nvim::state_ref::<NewScratchState>(lua).ok()?;
    let view = st.view.clone()?;
    drop(st);
    view.is_open(lua).then_some(view)
}

fn close_new_inner(lua: &Lua) -> LuaResult<()> {
    let view = {
        let mut st = nvim::state_mut::<NewScratchState>(lua)?;
        if st.closing {
            return Ok(());
        }
        st.closing = true;
        st.options.clear();
        st.error = None;
        st.selected = 1;
        st.view.take()
    };
    let _ = nvim::api(lua)?.cmd("stopinsert");
    if let Some(v) = view {
        v.close(lua)?;
    }
    nvim::state_mut::<NewScratchState>(lua)?.closing = false;
    Ok(())
}

fn render_new_result(lua: &Lua) -> LuaResult<()> {
    let Some(view) = new_mounted_view(lua) else {
        return Ok(());
    };
    let Some(preview) = view.preview(NEW_RESULT) else {
        return Ok(());
    };
    let (selected_ext, error) = {
        let st = nvim::state_ref::<NewScratchState>(lua)?;
        let ext = st
            .selected
            .checked_sub(1)
            .and_then(|idx| st.options.get(idx))
            .map(|opt| opt.ext().to_string());
        (ext, st.error.clone())
    };

    let first_line = if let Some(err) = error {
        StyledLine::styled(format!("Invalid type: {err}"), "DiagnosticError")
    } else if let Some(ext) = selected_ext {
        let dir = scratch_dir(lua)?;
        let today = today_local(lua)?;
        let name = crate::preview_daily_name(&dir, &ext, &today)
            .unwrap_or_else(|_| format!("scratch-{today}-000000.{ext}"));
        StyledLine::plain("File: ").push_styled(name, "String")
    } else {
        StyledLine::styled("Type a file extension (e.g. md, rs, sql)", "Comment")
    };

    let pane = PaneView::from_lines(vec![
        first_line,
        StyledLine::styled(
            "Keys: <CR> create  <C-n>/<C-p> select  <Esc> close",
            "Comment",
        ),
    ]);
    preview.set_view(lua, &pane)
}

fn set_new_query(lua: &Lua, query: &str) -> LuaResult<()> {
    let Some(view) = new_mounted_view(lua) else {
        return Ok(());
    };
    let Some(menu) = view.menu(NEW_TYPES) else {
        return Ok(());
    };

    let trimmed = query.trim();
    let needle = trimmed.trim_start_matches('.').to_ascii_lowercase();
    let all_types = effective_file_types(lua);
    let mut options: Vec<TypeOption> = Vec::new();
    let mut error = None;

    if !trimmed.is_empty() {
        match crate::normalize_ext(trimmed) {
            Ok(ext) => {
                let exists = all_types.iter().any(|t| t.eq_ignore_ascii_case(&ext));
                if !exists {
                    options.push(TypeOption::Custom(ext));
                }
            }
            Err(err) => {
                error = Some(err);
            }
        }
    }

    for ext in all_types {
        if needle.is_empty() || ext.to_ascii_lowercase().contains(&needle) {
            options.push(TypeOption::Existing(ext));
        }
    }

    let lines: Vec<StyledLine> = if options.is_empty() {
        vec![StyledLine::styled("(no matching file types)", "Comment")]
    } else {
        options
            .iter()
            .map(|opt| match opt {
                TypeOption::Custom(ext) => {
                    StyledLine::styled(format!(" + Create custom type: \"{ext}\""), "DiagnosticOk")
                }
                TypeOption::Existing(ext) => StyledLine::plain(format!(" {ext}")),
            })
            .collect()
    };

    let has_items = !options.is_empty();
    {
        let mut st = nvim::state_mut::<NewScratchState>(lua)?;
        st.options = options;
        st.selected = 1;
        st.error = error;
    }

    menu.set_items(lua, lines, has_items.then_some(1))?;
    render_new_result(lua)
}

fn move_new_selection(lua: &Lua, delta: isize) -> LuaResult<()> {
    let Some(view) = new_mounted_view(lua) else {
        return Ok(());
    };
    let Some(menu) = view.menu(NEW_TYPES) else {
        return Ok(());
    };
    let len = nvim::state_ref::<NewScratchState>(lua)?.options.len();
    if len == 0 {
        return Ok(());
    }
    let next = menu.move_cursor(lua, delta, len)?;
    nvim::state_mut::<NewScratchState>(lua)?.selected = next;
    render_new_result(lua)
}

fn confirm_new_inner(lua: &Lua) -> LuaResult<()> {
    let (selected, error) = {
        let st = nvim::state_ref::<NewScratchState>(lua)?;
        let opt = st
            .selected
            .checked_sub(1)
            .and_then(|idx| st.options.get(idx))
            .cloned();
        (opt, st.error.clone())
    };
    if error.is_some() {
        return Ok(());
    }
    let Some(opt) = selected else {
        return Ok(());
    };

    close_new_inner(lua)?;
    if let Some(path) = create_with_ext_inner(lua, "", opt.ext(), opt.is_custom())? {
        close_inner(lua)?;
        nvim::api(lua)?.open_in_editor(lua, &path, None, None)?;
    }
    Ok(())
}

fn new_file_inner(lua: &Lua) -> LuaResult<()> {
    if new_mounted_view(lua).is_some() {
        return close_new_inner(lua);
    }

    let view = ViewLayout::vertical(2)
        .child(
            Size::Fixed(1),
            View::input(
                NEW_INPUT,
                InputOpts::default()
                    .with_title("New Scratch")
                    .with_prompt("> "),
            ),
        )
        .child(
            Size::Fill,
            View::menu(
                NEW_TYPES,
                MenuOpts::default().with_title("File Type").focus(false),
            ),
        )
        .child(
            Size::Fixed(2),
            View::preview(NEW_RESULT, PreviewOpts::default().with_title("Result")),
        )
        .mount(
            lua,
            "NvimCoreScratchNew",
            compute_new_area,
            lua.create_function(|lua, ()| close_new_inner(lua))?,
        )?;

    if let Some(input) = view.input(NEW_INPUT) {
        input.on_change(
            lua,
            view.augroup,
            lua.create_function(|lua, query: String| set_new_query(lua, &query))?,
        )?;
        input.on_submit(
            lua,
            lua.create_function(|lua, _query: String| confirm_new_inner(lua))?,
        )?;
        input.on_cancel(lua, lua.create_function(|lua, ()| close_new_inner(lua))?)?;

        for mode_key in ["i", "n"] {
            let popup = input.popup();
            popup.bind_keymap(
                lua,
                mode_key,
                "<C-c>",
                lua.create_function(|lua, ()| close_new_inner(lua))?,
            )?;
            popup.bind_keymap(
                lua,
                mode_key,
                "<C-n>",
                lua.create_function(|lua, ()| move_new_selection(lua, 1))?,
            )?;
            popup.bind_keymap(
                lua,
                mode_key,
                "<C-p>",
                lua.create_function(|lua, ()| move_new_selection(lua, -1))?,
            )?;
            popup.bind_keymap(
                lua,
                mode_key,
                "<Down>",
                lua.create_function(|lua, ()| move_new_selection(lua, 1))?,
            )?;
            popup.bind_keymap(
                lua,
                mode_key,
                "<Up>",
                lua.create_function(|lua, ()| move_new_selection(lua, -1))?,
            )?;
        }
    }

    {
        let mut st = nvim::state_mut::<NewScratchState>(lua)?;
        st.view = Some(view);
        st.options.clear();
        st.selected = 1;
        st.error = None;
    }

    set_new_query(lua, "")
}

fn open_selected_inner(lua: &Lua) -> LuaResult<()> {
    let Some(file) = current_file(lua)? else {
        return Ok(());
    };
    close_inner(lua)?;
    nvim::api(lua)?.open_in_editor(lua, &file.path, None, None)
}

struct OpenBufs {
    bufs: Vec<i64>,
    has_modified: bool,
}

fn find_open_bufs(lua: &Lua, target: &str) -> LuaResult<OpenBufs> {
    let api = nvim::api(lua)?;
    let target_canon = std::fs::canonicalize(target).ok();
    let mut bufs = Vec::new();
    let mut has_modified = false;

    for buf in api.list_bufs()? {
        if !api.buf_is_valid(buf).unwrap_or(false) {
            continue;
        }
        let name = api.buf_get_name(buf)?;
        if name.is_empty() {
            continue;
        }
        let is_match = match (&target_canon, std::fs::canonicalize(&name).ok()) {
            (Some(t), Some(n)) => t == &n,
            _ => name == target,
        };
        if is_match {
            bufs.push(buf);
            if api
                .get_buf_option_bool(lua, buf, "modified")
                .unwrap_or(false)
            {
                has_modified = true;
            }
        }
    }
    Ok(OpenBufs { bufs, has_modified })
}

fn find_replacement_buf(lua: &Lua, excluding: &[i64]) -> LuaResult<i64> {
    let api = nvim::api(lua)?;
    for buf in api.list_bufs()? {
        if excluding.contains(&buf) || !api.buf_is_valid(buf).unwrap_or(false) {
            continue;
        }
        let listed = api
            .get_buf_option_bool(lua, buf, "buflisted")
            .unwrap_or(false);
        let buftype = api
            .get_buf_option_str(lua, buf, "buftype")
            .unwrap_or_default();
        if listed && buftype.is_empty() {
            return Ok(buf);
        }
    }
    api.create_buf(true, false)
}

fn wipe_file_buffers(lua: &Lua, target: &str) -> LuaResult<()> {
    let open = find_open_bufs(lua, target)?;
    if open.bufs.is_empty() {
        return Ok(());
    }

    let api = nvim::api(lua)?;
    let mut replacement: Option<i64> = None;
    for win in api.list_wins()? {
        if !api.win_is_valid(win).unwrap_or(false) {
            continue;
        }
        let cfg = api.win_get_config(win)?;
        let relative: String = cfg.get::<Option<String>>("relative")?.unwrap_or_default();
        if !relative.is_empty() {
            continue;
        }
        let cur_buf = api.win_get_buf(win)?;
        if open.bufs.contains(&cur_buf) {
            let next_buf = match replacement {
                Some(b) => b,
                None => {
                    let b = find_replacement_buf(lua, &open.bufs)?;
                    replacement = Some(b);
                    b
                }
            };
            api.win_set_buf(win, next_buf)?;
        }
    }

    for buf in open.bufs {
        let _ = api.cmd(&format!("silent! bwipeout! {buf}"));
    }
    let _ = api.cmd("redrawtabline");
    Ok(())
}

fn delete_selected_inner(lua: &Lua) -> LuaResult<()> {
    let Some(file) = current_file(lua)? else {
        return Ok(());
    };
    let open = find_open_bufs(lua, &file.path)?;
    let message = if open.has_modified {
        format!("Delete {} (unsaved changes)?", file.name)
    } else {
        format!("Delete {}?", file.name)
    };
    let target = file.path;
    let deleted_name = file.name.clone();
    let on_confirm = lua.create_function(move |lua, ()| {
        let dir = scratch_dir(lua)?;
        if let Err(err) = crate::delete_file(&dir, &target) {
            Toast::error(lua, &err)?;
            return Ok(());
        }
        wipe_file_buffers(lua, &target)?;
        render_list(lua, true)?;
        Toast::info(lua, &format!("Deleted {deleted_name}"))
    })?;
    Confirm::open(
        lua,
        ConfirmOpts::default()
            .with_title("Delete Scratch")
            .with_message(message)
            .with_confirm_label("Delete")
            .with_cancel_label("Cancel"),
        on_confirm,
    )?;
    Ok(())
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
