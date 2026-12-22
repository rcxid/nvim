//! Reusable modal multi-select and reorder dialog (`MultiSelect`) built on [`Popup`].

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::{
        confirm::{hide_cursor, restore_cursor},
        popup::{Popup, PopupOpts, viewport_rect},
    },
    layout::WinRect,
    renderer::PaneView,
};

const FOOTER_HINT: &str = " <Space> toggle  J/K move  <CR> save  q esc";

/// A single toggleable and reorderable entry inside a [`MultiSelect`] dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiSelectItem {
    pub value: String,
    pub label: String,
    pub selected: bool,
}

impl MultiSelectItem {
    pub fn new(value: impl Into<String>, label: impl Into<String>, selected: bool) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            selected,
        }
    }
}

/// Configuration options for opening a [`MultiSelect`] dialog.
#[derive(Debug, Clone)]
pub struct MultiSelectOpts {
    pub title: String,
    pub namespace: &'static str,
}

impl Default for MultiSelectOpts {
    fn default() -> Self {
        Self {
            title: "Select Items".to_string(),
            namespace: "nvim_core_multi_select",
        }
    }
}

impl MultiSelectOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
}

/// Handle to an open [`MultiSelect`] floating dialog.
#[derive(Debug, Clone)]
pub struct MultiSelect {
    popup: Popup,
}

fn compute_rect(lua: &Lua, items: &[MultiSelectItem], title: &str) -> LuaResult<WinRect> {
    let vp = viewport_rect(lua)?;
    let max_item_w = items
        .iter()
        .map(|it| it.label.chars().count() + 8)
        .max()
        .unwrap_or(20);
    let content_w = max_item_w
        .max(FOOTER_HINT.chars().count() + 2)
        .max(title.chars().count() + 6);
    let max_w = usize::try_from((vp.width - 4).max(30)).unwrap_or(80);
    // safe: clamped to `30..=max_w` where `max_w <= vp.width`.
    let width = content_w.clamp(30, max_w) as i64;

    let max_h = usize::try_from((vp.height - 4).max(6)).unwrap_or(20);
    let desired_h = items.len().max(1) + 2;
    // safe: clamped to `4..=max_h` where `max_h <= vp.height`.
    let height = desired_h.clamp(4, max_h) as i64;

    Ok(WinRect {
        row: ((vp.height - height) / 2).max(0),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    })
}

fn render_items(
    lua: &Lua,
    popup: &Popup,
    items: &[MultiSelectItem],
    cursor: usize,
) -> LuaResult<()> {
    let mut lines = Vec::with_capacity(items.len() + 2);
    for item in items {
        let (check, check_hl, label_hl) = if item.selected {
            ("[x]", "DiagnosticOk", "Normal")
        } else {
            ("[ ]", "Comment", "Comment")
        };
        lines.push(
            StyledLine::plain("  ")
                .push_styled(check, check_hl)
                .push_styled(format!(" {}", item.label), label_hl),
        );
    }
    if items.is_empty() {
        lines.push(StyledLine::styled("  (no items)", "Comment"));
    }
    lines.push(StyledLine::plain(""));
    lines.push(StyledLine::styled(FOOTER_HINT, "Comment"));

    let row = if items.is_empty() {
        1
    } else {
        cursor.min(items.len() - 1) + 1
    };
    let view = PaneView::from_lines(lines).with_cursor_row(row);
    popup.set_view(lua, &view)
}

impl MultiSelect {
    /// Open a centered multi-select & reorder dialog.
    /// Invokes `on_confirm(selected_values: string[])` when accepted with `<CR>`.
    pub fn open(
        lua: &Lua,
        items: Vec<MultiSelectItem>,
        opts: MultiSelectOpts,
        on_confirm: LuaFunction,
    ) -> LuaResult<Self> {
        let rect = compute_rect(lua, &items, &opts.title)?;
        let mut popup_opts = PopupOpts::default()
            .with_title(opts.title)
            .focus(true)
            .cursorline(true);
        popup_opts.namespace = opts.namespace;
        let popup = Popup::open(lua, rect, popup_opts)?;

        let state = Rc::new(RefCell::new(items));
        let cursor = Rc::new(Cell::new(0usize));
        let closed = Rc::new(Cell::new(false));
        let prev_guicursor = hide_cursor(lua)?;
        let augroup = nvim::api(lua)?.create_augroup(
            lua,
            &format!("NvimCoreMultiSelect_{}", popup.buf),
            true,
        )?;

        render_items(lua, &popup, &state.borrow(), cursor.get())?;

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

        let accept = {
            let close_fn = close_only.clone();
            let state = Rc::clone(&state);
            lua.create_function(move |lua, ()| {
                let selected: Vec<String> = state
                    .borrow()
                    .iter()
                    .filter(|it| it.selected)
                    .map(|it| it.value.clone())
                    .collect();
                close_fn.call::<()>(())?;
                let seq = lua.create_sequence_from(selected)?;
                on_confirm.call::<()>(seq)
            })?
        };

        let bind_move = |lhs: &str, delta: isize| -> LuaResult<()> {
            let popup_c = popup.clone();
            let state_c = Rc::clone(&state);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    let len = state_c.borrow().len();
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
                    render_items(lua, &popup_c, &state_c.borrow(), next)
                })?,
            )
        };
        bind_move("j", 1)?;
        bind_move("<Down>", 1)?;
        bind_move("k", -1)?;
        bind_move("<Up>", -1)?;

        let bind_reorder = |lhs: &str, delta: isize| -> LuaResult<()> {
            let popup_c = popup.clone();
            let state_c = Rc::clone(&state);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    let mut list = state_c.borrow_mut();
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
                    render_items(lua, &popup_c, &list, target)
                })?,
            )
        };
        bind_reorder("J", 1)?;
        bind_reorder("K", -1)?;

        {
            let popup_c = popup.clone();
            let state_c = Rc::clone(&state);
            let cursor_c = Rc::clone(&cursor);
            popup.bind_keymap(
                lua,
                "n",
                "<Space>",
                lua.create_function(move |lua, ()| {
                    let mut list = state_c.borrow_mut();
                    let len = list.len();
                    if len == 0 {
                        return Ok(());
                    }
                    let cur = cursor_c.get().min(len - 1);
                    if let Some(item) = list.get_mut(cur) {
                        item.selected = !item.selected;
                    }
                    render_items(lua, &popup_c, &list, cur)
                })?,
            )?;
        }

        popup.bind_keymap(lua, "n", "<CR>", accept)?;
        for lhs in ["q", "<Esc>"] {
            popup.bind_keymap(lua, "n", lhs, close_only.clone())?;
        }

        let close_opts = lua.create_table_with_capacity(0, 2)?;
        close_opts.set("group", augroup)?;
        close_opts.set("callback", close_only)?;
        let api = nvim::api(lua)?;
        let win_id = popup.win;
        let win_closed_cb = lua.create_function(move |_, ev: LuaTable| {
            let matched: Option<String> = ev.get("match")?;
            if matched.and_then(|s| s.parse::<i64>().ok()) == Some(win_id) {
                let cb: LuaFunction = close_opts.get("callback")?;
                cb.call::<()>(())?;
            }
            Ok(())
        })?;
        let ev_opts = lua.create_table_with_capacity(0, 2)?;
        ev_opts.set("group", augroup)?;
        ev_opts.set("callback", win_closed_cb)?;
        api.create_autocmd("WinClosed", &ev_opts)?;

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
    fn multi_select_item_preserves_fields() {
        let item = MultiSelectItem::new("tree", "tree (action)", true);
        assert_eq!(item.value, "tree");
        assert_eq!(item.label, "tree (action)");
        assert!(item.selected);
    }
}
