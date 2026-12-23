//! Reusable modal multi-binding real-time keymap editor (`KeymapCapture`) built on [`Popup`].

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::{
        Toast,
        popup::{Popup, PopupOpts, hide_cursor, restore_cursor, viewport_rect},
    },
    layout::WinRect,
    renderer::PaneView,
};

const LIST_FOOTER: &str = " a add  r replace  d del  c clear  <CR> save  q esc";
const CAPTURE_FOOTER: &str = " <CR> apply  <BS> clear  <Esc> back";

/// Configuration options for opening a [`KeymapCapture`] dialog.
#[derive(Debug, Clone)]
pub struct KeymapCaptureOpts {
    pub title: String,
    pub current: Vec<String>,
    pub namespace: &'static str,
    pub on_check: Option<LuaFunction>,
}

impl Default for KeymapCaptureOpts {
    fn default() -> Self {
        Self {
            title: "Capture Keymap".to_string(),
            current: Vec::new(),
            namespace: "nvim_core_keymap_capture",
            on_check: None,
        }
    }
}

impl KeymapCaptureOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn with_current(mut self, current: Vec<String>) -> Self {
        self.current = current;
        self
    }

    /// Optional callback invoked on every captured key chord to display live conflict hints.
    /// Expected return value: Lua sequence of `{ text = string, hl = string }` tables.
    pub fn with_on_check(mut self, on_check: LuaFunction) -> Self {
        self.on_check = Some(on_check);
        self
    }
}

struct CaptureHint {
    text: String,
    hl: &'static str,
}

fn map_hint_hl(hl: Option<&str>) -> &'static str {
    match hl {
        Some("DiagnosticError") => "DiagnosticError",
        Some("DiagnosticInfo") => "DiagnosticInfo",
        Some("Comment") => "Comment",
        _ => "DiagnosticWarn",
    }
}

fn eval_hints(on_check: &Option<LuaFunction>, chord: &str) -> Vec<CaptureHint> {
    if chord.is_empty() {
        return Vec::new();
    }
    let Some(cb) = on_check else {
        return Vec::new();
    };
    let Ok(tbl) = cb.call::<LuaTable>(chord.to_string()) else {
        return Vec::new();
    };
    let mut hints = Vec::new();
    for row in tbl.sequence_values::<LuaTable>().flatten() {
        let Ok(text) = row.get::<String>("text") else {
            continue;
        };
        let hl_raw = row.get::<Option<String>>("hl").ok().flatten();
        let hl = map_hint_hl(hl_raw.as_deref());
        hints.push(CaptureHint { text, hl });
    }
    hints
}

fn blocking_conflict_message(hints: &[CaptureHint]) -> Option<String> {
    let errors: Vec<&str> = hints
        .iter()
        .filter(|h| h.hl == "DiagnosticError")
        .map(|h| h.text.as_str())
        .collect();
    if errors.is_empty() {
        None
    } else {
        Some(errors.join("\n"))
    }
}

/// Handle to an open [`KeymapCapture`] floating dialog.
#[derive(Debug, Clone)]
pub struct KeymapCapture {
    popup: Popup,
}

enum CaptureTarget {
    Add,
    Replace(usize),
}

fn compute_rect(lua: &Lua, title: &str, body_lines: usize) -> LuaResult<WinRect> {
    let vp = viewport_rect(lua)?;
    let content_w = LIST_FOOTER
        .chars()
        .count()
        .max(CAPTURE_FOOTER.chars().count())
        .max(title.chars().count() + 6)
        .max(52)
        + 2;
    let max_w = usize::try_from((vp.width - 4).max(36)).unwrap_or(68);
    // safe: clamped to `36..=max_w` where `max_w <= vp.width`.
    let width = content_w.clamp(36, max_w) as i64;
    let max_h = usize::try_from((vp.height - 4).max(5)).unwrap_or(16);
    // safe: clamped to `4..=max_h` where `max_h <= vp.height`.
    let height = (body_lines + 2).clamp(4, max_h) as i64;
    Ok(WinRect {
        row: ((vp.height - height) / 2).max(0),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    })
}

fn render_list(
    lua: &Lua,
    popup: &Popup,
    title: &str,
    bindings: &[String],
    cursor: usize,
) -> LuaResult<()> {
    let mut lines = Vec::with_capacity(bindings.len().max(1) + 2);
    if bindings.is_empty() {
        lines.push(StyledLine::styled(
            "  (unbound - press a to add)",
            "Comment",
        ));
    } else {
        let active = cursor.min(bindings.len() - 1);
        for (idx, binding) in bindings.iter().enumerate() {
            let is_active = idx == active;
            let marker = if is_active { " ▸ " } else { "   " };
            let hl = if is_active { "Title" } else { "Normal" };
            lines.push(
                StyledLine::styled(format!("{marker}{}. ", idx + 1), "Comment")
                    .push_styled(binding.clone(), hl),
            );
        }
    }
    let body_count = lines.len();
    lines.push(StyledLine::empty());
    lines.push(StyledLine::styled(LIST_FOOTER, "Comment"));

    let rect = compute_rect(lua, title, body_count)?;
    popup.set_rect(lua, rect)?;
    let row = if bindings.is_empty() {
        1
    } else {
        cursor.min(bindings.len() - 1) + 1
    };
    let view = PaneView::from_lines(lines).with_cursor_row(row);
    popup.set_view(lua, &view)
}

fn render_capture(
    lua: &Lua,
    popup: &Popup,
    title: &str,
    target_desc: &str,
    captured: &[String],
    hints: &[CaptureHint],
) -> LuaResult<()> {
    let cap_line = if captured.is_empty() {
        StyledLine::plain("  Captured: ").push_styled("(press any key...)", "Comment")
    } else {
        StyledLine::plain("  Captured: ").push_styled(format!(" {} ", captured.join("")), "Search")
    };
    let mut lines = Vec::with_capacity(4 + hints.len());
    lines.push(StyledLine::plain("  Target:   ").push_styled(target_desc.to_string(), "Title"));
    lines.push(cap_line);
    for hint in hints {
        lines.push(StyledLine::styled(format!("  {}", hint.text), hint.hl));
    }
    let body_lines = 2 + hints.len();
    lines.push(StyledLine::empty());
    lines.push(StyledLine::styled(CAPTURE_FOOTER, "Comment"));
    let rect = compute_rect(lua, title, body_lines)?;
    popup.set_rect(lua, rect)?;
    let view = PaneView::from_lines(lines).with_cursor_row(1);
    popup.set_view(lua, &view)
}

fn capture_next_key(lua: &Lua) -> LuaResult<String> {
    let api = nvim::api(lua)?;
    let raw = api.getcharstr()?;
    api.keytrans(&raw)
}

fn start_capture(
    lua: &Lua,
    popup: Popup,
    title: String,
    bindings: Rc<RefCell<Vec<String>>>,
    cursor: Rc<Cell<usize>>,
    closed: Rc<Cell<bool>>,
    capturing: Rc<Cell<bool>>,
    on_check: Option<LuaFunction>,
    target: CaptureTarget,
) -> LuaResult<()> {
    if closed.get() || capturing.replace(true) {
        return Ok(());
    }
    let target_desc = match &target {
        CaptureTarget::Add => "Add new binding".to_string(),
        CaptureTarget::Replace(idx) => {
            let old = bindings
                .borrow()
                .get(*idx)
                .cloned()
                .unwrap_or_else(|| "(none)".to_string());
            format!("Replace #{}: {old}", idx + 1)
        }
    };
    render_capture(lua, &popup, &title, &target_desc, &[], &[])?;

    let step = lua.create_function(move |lua, ()| {
        let mut captured: Vec<String> = Vec::new();
        loop {
            if closed.get() || !popup.is_valid(lua).unwrap_or(false) {
                break;
            }
            let _ = nvim::api(lua)?.cmd("redraw");
            let Ok(key) = capture_next_key(lua) else {
                break;
            };
            if closed.get() {
                break;
            }

            match key.as_str() {
                "<Esc>" => break,
                "<CR>" => {
                    let chord = captured.join("");
                    if !chord.is_empty() {
                        let hints = eval_hints(&on_check, &chord);
                        if let Some(msg) = blocking_conflict_message(&hints) {
                            let _ = Toast::error(lua, &format!("Keymap conflict: {chord}\n{msg}"));
                            continue;
                        }
                        let mut list = bindings.borrow_mut();
                        match target {
                            CaptureTarget::Add => {
                                if !list.iter().any(|k| k == &chord) {
                                    list.push(chord);
                                    cursor.set(list.len() - 1);
                                }
                            }
                            CaptureTarget::Replace(idx) => {
                                if let Some(slot) = list.get_mut(idx) {
                                    *slot = chord;
                                    cursor.set(idx);
                                } else {
                                    list.push(chord);
                                    cursor.set(list.len() - 1);
                                }
                            }
                        }
                    }
                    break;
                }
                "<BS>" | "<Del>" => {
                    captured.clear();
                    render_capture(lua, &popup, &title, &target_desc, &captured, &[])?;
                }
                "" => continue,
                other => {
                    captured.push(other.to_string());
                    let hints = eval_hints(&on_check, &captured.join(""));
                    render_capture(lua, &popup, &title, &target_desc, &captured, &hints)?;
                }
            }
        }
        capturing.set(false);
        if !closed.get() && popup.is_valid(lua).unwrap_or(false) {
            render_list(lua, &popup, &title, &bindings.borrow(), cursor.get())?;
        }
        Ok(())
    })?;
    nvim::api(lua)?.schedule(step)
}

impl KeymapCapture {
    /// Open a centered multi-binding keymap editor.
    /// Invokes `on_confirm(keys: string[])` when saved with `<CR>`.
    pub fn open(lua: &Lua, opts: KeymapCaptureOpts, on_confirm: LuaFunction) -> LuaResult<Self> {
        let initial_len = opts.current.len().max(1);
        let rect = compute_rect(lua, &opts.title, initial_len)?;
        let mut popup_opts = PopupOpts::default()
            .with_title(opts.title.clone())
            .focus(true)
            .cursorline(false);
        popup_opts.namespace = opts.namespace;
        let popup = Popup::open(lua, rect, popup_opts)?;

        let title = opts.title;
        let on_check = opts.on_check;
        let bindings = Rc::new(RefCell::new(opts.current));
        let cursor = Rc::new(Cell::new(0usize));
        let closed = Rc::new(Cell::new(false));
        let capturing = Rc::new(Cell::new(false));
        let prev_guicursor = hide_cursor(lua)?;
        let augroup = nvim::api(lua)?.create_augroup(
            lua,
            &format!("NvimCoreKeymapCapture_{}", popup.buf),
            true,
        )?;

        render_list(lua, &popup, &title, &bindings.borrow(), cursor.get())?;

        let close_only = {
            let popup = popup.clone();
            let closed = Rc::clone(&closed);
            lua.create_function(move |lua, ()| {
                if closed.replace(true) {
                    return Ok(());
                }
                restore_cursor(lua, &prev_guicursor);
                if let Ok(api) = nvim::api(lua) {
                    let _ = api.del_augroup_by_id(augroup);
                }
                popup.close(lua)
            })?
        };

        let bind_move = |lhs: &str, delta: isize| -> LuaResult<()> {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let bindings_c = Rc::clone(&bindings);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    let len = bindings_c.borrow().len();
                    if len == 0 {
                        return Ok(());
                    }
                    let cur = cursor_c.get().min(len - 1);
                    let next = if delta < 0 {
                        cur.saturating_sub(1)
                    } else {
                        (cur + 1).min(len - 1)
                    };
                    cursor_c.set(next);
                    render_list(lua, &popup_c, &title_c, &bindings_c.borrow(), next)
                })?,
            )
        };
        bind_move("j", 1)?;
        bind_move("<Down>", 1)?;
        bind_move("k", -1)?;
        bind_move("<Up>", -1)?;

        {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let bindings_c = Rc::clone(&bindings);
            let cursor_c = Rc::clone(&cursor);
            let closed_c = Rc::clone(&closed);
            let capturing_c = Rc::clone(&capturing);
            let on_check_c = on_check.clone();
            popup.bind_keymap(
                lua,
                "n",
                "a",
                lua.create_function(move |lua, ()| {
                    start_capture(
                        lua,
                        popup_c.clone(),
                        title_c.clone(),
                        Rc::clone(&bindings_c),
                        Rc::clone(&cursor_c),
                        Rc::clone(&closed_c),
                        Rc::clone(&capturing_c),
                        on_check_c.clone(),
                        CaptureTarget::Add,
                    )
                })?,
            )?;
        }

        {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let bindings_c = Rc::clone(&bindings);
            let cursor_c = Rc::clone(&cursor);
            let closed_c = Rc::clone(&closed);
            let capturing_c = Rc::clone(&capturing);
            let on_check_c = on_check.clone();
            popup.bind_keymap(
                lua,
                "n",
                "r",
                lua.create_function(move |lua, ()| {
                    let len = bindings_c.borrow().len();
                    let target = if len == 0 {
                        CaptureTarget::Add
                    } else {
                        CaptureTarget::Replace(cursor_c.get().min(len - 1))
                    };
                    start_capture(
                        lua,
                        popup_c.clone(),
                        title_c.clone(),
                        Rc::clone(&bindings_c),
                        Rc::clone(&cursor_c),
                        Rc::clone(&closed_c),
                        Rc::clone(&capturing_c),
                        on_check_c.clone(),
                        target,
                    )
                })?,
            )?;
        }

        {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let bindings_c = Rc::clone(&bindings);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                "d",
                lua.create_function(move |lua, ()| {
                    let mut list = bindings_c.borrow_mut();
                    if list.is_empty() {
                        return Ok(());
                    }
                    let idx = cursor_c.get().min(list.len() - 1);
                    list.remove(idx);
                    let next = if list.is_empty() {
                        0
                    } else {
                        idx.min(list.len() - 1)
                    };
                    cursor_c.set(next);
                    render_list(lua, &popup_c, &title_c, &list, next)
                })?,
            )?;
        }

        {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let bindings_c = Rc::clone(&bindings);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                "c",
                lua.create_function(move |lua, ()| {
                    bindings_c.borrow_mut().clear();
                    cursor_c.set(0);
                    render_list(lua, &popup_c, &title_c, &[], 0)
                })?,
            )?;
        }

        {
            let close_fn = close_only.clone();
            let bindings_c = Rc::clone(&bindings);
            let on_check_c = on_check.clone();
            popup.bind_keymap(
                lua,
                "n",
                "<CR>",
                lua.create_function(move |lua, ()| {
                    let result = bindings_c.borrow().clone();
                    for chord in &result {
                        let hints = eval_hints(&on_check_c, chord);
                        if let Some(msg) = blocking_conflict_message(&hints) {
                            let _ = Toast::error(
                                lua,
                                &format!("Cannot save, keymap conflict: {chord}\n{msg}"),
                            );
                            return Ok(());
                        }
                    }
                    close_fn.call::<()>(())?;
                    let seq = lua.create_sequence_from(result)?;
                    on_confirm.call::<()>(seq)
                })?,
            )?;
        }

        for lhs in ["q", "<Esc>"] {
            popup.bind_keymap(lua, "n", lhs, close_only.clone())?;
        }

        let win_id = popup.win;
        let win_closed_cb = lua.create_function(move |_, ev: LuaTable| {
            let matched: Option<String> = ev.get("match")?;
            if matched.and_then(|s| s.parse::<i64>().ok()) == Some(win_id) {
                close_only.call::<()>(())?;
            }
            Ok(())
        })?;
        let ev_opts = lua.create_table_with_capacity(0, 2)?;
        ev_opts.set("group", augroup)?;
        ev_opts.set("callback", win_closed_cb)?;
        nvim::api(lua)?.create_autocmd("WinClosed", &ev_opts)?;

        Ok(Self { popup })
    }

    /// Close this dialog if it is still open.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        self.popup.close(lua)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keymap_capture_opts_preserves_bindings() {
        let opts = KeymapCaptureOpts::default()
            .with_title("comment.toggle_line")
            .with_current(vec!["<C-/>".to_string(), "<C-_>".to_string()]);
        assert_eq!(opts.title, "comment.toggle_line");
        assert_eq!(opts.current, vec!["<C-/>", "<C-_>"]);
    }

    #[test]
    fn blocking_conflict_message_only_triggers_on_error_hints() {
        let warn_only = vec![CaptureHint {
            text: "built-in".to_string(),
            hl: "DiagnosticWarn",
        }];
        assert_eq!(blocking_conflict_message(&warn_only), None);

        let with_err = vec![
            CaptureHint {
                text: "warn".to_string(),
                hl: "DiagnosticWarn",
            },
            CaptureHint {
                text: "conflict with tree.toggle".to_string(),
                hl: "DiagnosticError",
            },
        ];
        assert_eq!(
            blocking_conflict_message(&with_err).as_deref(),
            Some("conflict with tree.toggle")
        );
    }
}
