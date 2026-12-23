//! Reusable modal editable and reorderable string list dialog (`ListEditor`) built on [`Popup`].

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::{
        Input, InputOpts,
        popup::{Popup, PopupOpts, hide_cursor, restore_cursor, viewport_rect},
    },
    layout::WinRect,
    renderer::PaneView,
};

const FOOTER_HINT: &str = " a add  r edit  d del  J/K move  c clear  <CR> save  q esc";

/// Configuration options for opening a [`ListEditor`] dialog.
#[derive(Debug, Clone)]
pub struct ListEditorOpts {
    pub title: String,
    pub items: Vec<String>,
    pub namespace: &'static str,
    pub deduplicate: bool,
    pub item_label: &'static str,
}

impl Default for ListEditorOpts {
    fn default() -> Self {
        Self {
            title: "Edit List".to_string(),
            items: Vec::new(),
            namespace: "nvim_core_list_editor",
            deduplicate: true,
            item_label: "Item",
        }
    }
}

impl ListEditorOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.items = items;
        self
    }

    pub fn deduplicate(mut self, deduplicate: bool) -> Self {
        self.deduplicate = deduplicate;
        self
    }

    pub fn with_item_label(mut self, label: &'static str) -> Self {
        self.item_label = label;
        self
    }
}

/// Handle to an open [`ListEditor`] floating dialog.
#[derive(Debug, Clone)]
pub struct ListEditor {
    popup: Popup,
}

fn normalize_entry(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

fn apply_add(items: &mut Vec<String>, raw: &str, deduplicate: bool) -> Option<usize> {
    let value = normalize_entry(raw)?;
    if deduplicate && let Some(pos) = items.iter().position(|it| it == &value) {
        return Some(pos);
    }
    items.push(value);
    Some(items.len() - 1)
}

fn apply_edit(items: &mut Vec<String>, idx: usize, raw: &str, deduplicate: bool) -> Option<usize> {
    let value = normalize_entry(raw)?;
    if deduplicate
        && let Some(pos) = items
            .iter()
            .enumerate()
            .position(|(i, it)| i != idx && it == &value)
    {
        return Some(pos);
    }
    if let Some(slot) = items.get_mut(idx) {
        *slot = value;
        Some(idx)
    } else {
        items.push(value);
        Some(items.len() - 1)
    }
}

fn compute_rect(lua: &Lua, title: &str, items: &[String]) -> LuaResult<WinRect> {
    let vp = viewport_rect(lua)?;
    let max_item_w = items
        .iter()
        .enumerate()
        .map(|(i, it)| it.chars().count() + (i + 1).to_string().len() + 6)
        .max()
        .unwrap_or(28);
    let content_w = max_item_w
        .max(FOOTER_HINT.chars().count() + 2)
        .max(title.chars().count() + 6);
    let max_w = usize::try_from((vp.width - 4).max(36)).unwrap_or(72);
    // safe: clamped to `36..=max_w` where `max_w <= vp.width`.
    let width = content_w.clamp(36, max_w) as i64;

    let max_h = usize::try_from((vp.height - 4).max(5)).unwrap_or(18);
    let body_lines = items.len().max(1);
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
    items: &[String],
    cursor: usize,
) -> LuaResult<()> {
    let mut lines = Vec::with_capacity(items.len().max(1) + 2);
    if items.is_empty() {
        lines.push(StyledLine::styled("  (empty - press a to add)", "Comment"));
    } else {
        let active = cursor.min(items.len() - 1);
        for (idx, item) in items.iter().enumerate() {
            let is_active = idx == active;
            let marker = if is_active { " ▸ " } else { "   " };
            let hl = if is_active { "Title" } else { "Normal" };
            lines.push(
                StyledLine::styled(format!("{marker}{}. ", idx + 1), "Comment")
                    .push_styled(item.clone(), hl),
            );
        }
    }
    lines.push(StyledLine::empty());
    lines.push(StyledLine::styled(FOOTER_HINT, "Comment"));

    let rect = compute_rect(lua, title, items)?;
    popup.set_rect(lua, rect)?;
    let row = if items.is_empty() {
        1
    } else {
        cursor.min(items.len() - 1) + 1
    };
    let view = PaneView::from_lines(lines).with_cursor_row(row);
    popup.set_view(lua, &view)
}

fn open_item_prompt(
    lua: &Lua,
    popup: Popup,
    title: String,
    items: Rc<RefCell<Vec<String>>>,
    cursor: Rc<Cell<usize>>,
    closed: Rc<Cell<bool>>,
    prev_guicursor: Option<String>,
    deduplicate: bool,
    prompt_title: String,
    default: String,
    edit_idx: Option<usize>,
) -> LuaResult<()> {
    restore_cursor(lua, &prev_guicursor);
    let cb = lua.create_function(move |lua, value: String| {
        if closed.get() || !popup.is_valid(lua).unwrap_or(false) {
            return Ok(());
        }
        let next_cursor = {
            let mut list = items.borrow_mut();
            match edit_idx {
                Some(idx) => apply_edit(&mut list, idx, &value, deduplicate),
                None => apply_add(&mut list, &value, deduplicate),
            }
        };
        if let Some(next) = next_cursor {
            cursor.set(next);
        }
        let _ = hide_cursor(lua);
        render_list(lua, &popup, &title, &items.borrow(), cursor.get())
    })?;
    let _ = Input::prompt(
        lua,
        InputOpts::default()
            .with_title(prompt_title)
            .with_default(default),
        cb,
    )?;
    Ok(())
}

impl ListEditor {
    /// Open a centered free-form string list editor.
    /// Invokes `on_confirm(items: string[])` when saved with `<CR>`.
    pub fn open(lua: &Lua, opts: ListEditorOpts, on_confirm: LuaFunction) -> LuaResult<Self> {
        let rect = compute_rect(lua, &opts.title, &opts.items)?;
        let mut popup_opts = PopupOpts::default()
            .with_title(opts.title.clone())
            .focus(true)
            .cursorline(false);
        popup_opts.namespace = opts.namespace;
        let popup = Popup::open(lua, rect, popup_opts)?;

        let title = opts.title;
        let deduplicate = opts.deduplicate;
        let item_label = opts.item_label;
        let items = Rc::new(RefCell::new(opts.items));
        let cursor = Rc::new(Cell::new(0usize));
        let closed = Rc::new(Cell::new(false));
        let prev_guicursor = hide_cursor(lua)?;
        let augroup = nvim::api(lua)?.create_augroup(
            lua,
            &format!("NvimCoreListEditor_{}", popup.buf),
            true,
        )?;

        render_list(lua, &popup, &title, &items.borrow(), cursor.get())?;

        let close_only = {
            let popup = popup.clone();
            let closed = Rc::clone(&closed);
            let prev = prev_guicursor.clone();
            lua.create_function(move |lua, ()| {
                if closed.replace(true) {
                    return Ok(());
                }
                restore_cursor(lua, &prev);
                if let Ok(api) = nvim::api(lua) {
                    let _ = api.del_augroup_by_id(augroup);
                }
                popup.close(lua)
            })?
        };

        // Re-hide cursor when returning from a cancelled child `Input::prompt`.
        {
            let closed_c = Rc::clone(&closed);
            let win_enter_opts = lua.create_table_with_capacity(0, 3)?;
            win_enter_opts.set("group", augroup)?;
            win_enter_opts.set("buffer", popup.buf)?;
            win_enter_opts.set(
                "callback",
                lua.create_function(move |lua, ()| {
                    if !closed_c.get() {
                        let _ = hide_cursor(lua);
                    }
                    Ok(())
                })?,
            )?;
            nvim::api(lua)?.create_autocmd("BufEnter", &win_enter_opts)?;
        }

        let bind_move = |lhs: &str, delta: isize| -> LuaResult<()> {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let items_c = Rc::clone(&items);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    let len = items_c.borrow().len();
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
                    render_list(lua, &popup_c, &title_c, &items_c.borrow(), next)
                })?,
            )
        };
        bind_move("j", 1)?;
        bind_move("<Down>", 1)?;
        bind_move("k", -1)?;
        bind_move("<Up>", -1)?;

        let bind_reorder = |lhs: &str, delta: isize| -> LuaResult<()> {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let items_c = Rc::clone(&items);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    let mut list = items_c.borrow_mut();
                    let len = list.len();
                    if len <= 1 {
                        return Ok(());
                    }
                    let cur = cursor_c.get().min(len - 1);
                    let target = if delta < 0 {
                        if cur == 0 {
                            return Ok(());
                        }
                        cur - 1
                    } else {
                        if cur + 1 >= len {
                            return Ok(());
                        }
                        cur + 1
                    };
                    list.swap(cur, target);
                    cursor_c.set(target);
                    render_list(lua, &popup_c, &title_c, &list, target)
                })?,
            )
        };
        bind_reorder("J", 1)?;
        bind_reorder("K", -1)?;

        {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let items_c = Rc::clone(&items);
            let cursor_c = Rc::clone(&cursor);
            let closed_c = Rc::clone(&closed);
            let prev_c = prev_guicursor.clone();
            popup.bind_keymap(
                lua,
                "n",
                "a",
                lua.create_function(move |lua, ()| {
                    open_item_prompt(
                        lua,
                        popup_c.clone(),
                        title_c.clone(),
                        Rc::clone(&items_c),
                        Rc::clone(&cursor_c),
                        Rc::clone(&closed_c),
                        prev_c.clone(),
                        deduplicate,
                        format!("Add {item_label}"),
                        String::new(),
                        None,
                    )
                })?,
            )?;
        }

        let bind_edit = |lhs: &str| -> LuaResult<()> {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let items_c = Rc::clone(&items);
            let cursor_c = Rc::clone(&cursor);
            let closed_c = Rc::clone(&closed);
            let prev_c = prev_guicursor.clone();
            popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    let (edit_idx, default, prompt_title) = {
                        let list = items_c.borrow();
                        if list.is_empty() {
                            (None, String::new(), format!("Add {item_label}"))
                        } else {
                            let idx = cursor_c.get().min(list.len() - 1);
                            let val = list.get(idx).cloned().unwrap_or_default();
                            (Some(idx), val, format!("Edit {item_label} #{}", idx + 1))
                        }
                    };
                    open_item_prompt(
                        lua,
                        popup_c.clone(),
                        title_c.clone(),
                        Rc::clone(&items_c),
                        Rc::clone(&cursor_c),
                        Rc::clone(&closed_c),
                        prev_c.clone(),
                        deduplicate,
                        prompt_title,
                        default,
                        edit_idx,
                    )
                })?,
            )
        };
        bind_edit("r")?;
        bind_edit("e")?;

        {
            let popup_c = popup.clone();
            let title_c = title.clone();
            let items_c = Rc::clone(&items);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                "d",
                lua.create_function(move |lua, ()| {
                    let mut list = items_c.borrow_mut();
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
            let items_c = Rc::clone(&items);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                "c",
                lua.create_function(move |lua, ()| {
                    items_c.borrow_mut().clear();
                    cursor_c.set(0);
                    render_list(lua, &popup_c, &title_c, &[], 0)
                })?,
            )?;
        }

        {
            let close_fn = close_only.clone();
            let items_c = Rc::clone(&items);
            popup.bind_keymap(
                lua,
                "n",
                "<CR>",
                lua.create_function(move |lua, ()| {
                    let result = items_c.borrow().clone();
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
    fn list_editor_opts_preserves_fields() {
        let opts = ListEditorOpts::default()
            .with_title("scratch.file_types")
            .with_items(vec!["md".to_string(), "rs".to_string()])
            .deduplicate(true)
            .with_item_label("Extension");
        assert_eq!(opts.title, "scratch.file_types");
        assert_eq!(opts.items, vec!["md", "rs"]);
        assert!(opts.deduplicate);
        assert_eq!(opts.item_label, "Extension");
    }

    #[test]
    fn apply_add_trims_and_deduplicates() {
        let mut items = vec!["md".to_string(), "txt".to_string()];
        assert_eq!(apply_add(&mut items, "   ", true), None);
        assert_eq!(apply_add(&mut items, " md ", true), Some(0));
        assert_eq!(items.len(), 2);
        assert_eq!(apply_add(&mut items, " rs ", true), Some(2));
        assert_eq!(items, vec!["md", "txt", "rs"]);
    }

    #[test]
    fn apply_edit_replaces_or_deduplicates() {
        let mut items = vec!["md".to_string(), "txt".to_string()];
        assert_eq!(apply_edit(&mut items, 1, "  ", true), None);
        assert_eq!(apply_edit(&mut items, 1, "md", true), Some(0));
        assert_eq!(items, vec!["md", "txt"]);
        assert_eq!(apply_edit(&mut items, 1, "lua", true), Some(1));
        assert_eq!(items, vec!["md", "lua"]);
    }
}
