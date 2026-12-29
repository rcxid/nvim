//! Reusable fixed-size paginated list dialog (`PagedList`) built on [`Popup`] and [`PaneView`].

use std::{cell::RefCell, rc::Rc};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::popup::{Popup, PopupOpts, hide_cursor, restore_cursor, viewport_rect},
    layout::WinRect,
    renderer::PaneView,
};

pub const DEFAULT_PAGE_SIZE: usize = 10;
pub const DEFAULT_LIST_WIDTH: i64 = 78;

/// Half-open item range `[start, end)` for a clamped 0-based page index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRange {
    pub page: usize,
    pub total_pages: usize,
    pub start: usize,
    pub end: usize,
}

/// 0-based page and row cursor inside a paginated list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PagedCursor {
    pub page: usize,
    pub cursor: usize,
}

/// Computed fixed window geometry and effective page size for a [`PagedList`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PagedGeom {
    pub rect: WinRect,
    pub page_size: usize,
    pub width: usize,
}

/// Compute a clamped 0-based page range for `total_items` split by `page_size`.
pub fn paginate(total_items: usize, page: usize, page_size: usize) -> PageRange {
    let size = page_size.max(1);
    let total_pages = if total_items == 0 {
        1
    } else {
        total_items.div_ceil(size)
    };
    let clamped_page = page.min(total_pages - 1);
    let start = clamped_page.saturating_mul(size).min(total_items);
    let end = start.saturating_add(size).min(total_items);
    PageRange {
        page: clamped_page,
        total_pages,
        start,
        end,
    }
}

/// Clamp a 0-based cursor row inside the current page length.
pub fn clamp_cursor(cursor: usize, page_len: usize) -> usize {
    if page_len == 0 {
        0
    } else {
        cursor.min(page_len - 1)
    }
}

/// Move cursor by `delta` rows, wrapping seamlessly across page boundaries.
pub fn step_selection(
    total: usize,
    page: usize,
    cursor: usize,
    page_size: usize,
    delta: isize,
) -> PagedCursor {
    if total == 0 {
        return PagedCursor { page: 0, cursor: 0 };
    }
    let size = page_size.max(1);
    let range = paginate(total, page, size);
    let page_len = range.end.saturating_sub(range.start);
    let cur = clamp_cursor(cursor, page_len);
    let global = (range.start + cur).min(total - 1);
    let step = delta.unsigned_abs() % total;
    let next_global = if delta >= 0 {
        (global + step) % total
    } else {
        (global + total - step) % total
    };
    PagedCursor {
        page: next_global / size,
        cursor: next_global % size,
    }
}

/// Move page by `delta`, clamping at the first and last page and keeping cursor in bounds.
pub fn step_page(
    total: usize,
    page: usize,
    cursor: usize,
    page_size: usize,
    delta: isize,
) -> PagedCursor {
    let range = paginate(total, page, page_size);
    if range.total_pages <= 1 {
        return PagedCursor {
            page: range.page,
            cursor: clamp_cursor(cursor, range.end.saturating_sub(range.start)),
        };
    }
    let next_page = if delta >= 0 {
        range.page.saturating_add(1).min(range.total_pages - 1)
    } else {
        range.page.saturating_sub(1)
    };
    let next_range = paginate(total, next_page, page_size);
    let next_len = next_range.end.saturating_sub(next_range.start);
    PagedCursor {
        page: next_range.page,
        cursor: clamp_cursor(cursor, next_len),
    }
}

/// Truncate `text` to at most `max_chars` characters, appending `…` when truncated.
pub fn truncate_ellipsis(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars().take(max_chars - 1) {
        out.push(ch);
    }
    out.push('…');
    out
}

/// Compute centered fixed dimensions clamped safely to the current editor viewport.
pub fn compute_paged_geom(
    lua: &Lua,
    desired_width: i64,
    desired_page_size: usize,
) -> LuaResult<PagedGeom> {
    let vp = viewport_rect(lua)?;
    let max_width = (vp.width - 4).max(36).min(vp.width);
    let width = desired_width.max(36).min(max_width);
    let max_page = (vp.height - 6).clamp(3, 100);
    // safe: `max_page` is clamped to `3..=100`, well inside `usize`.
    let page_size = desired_page_size.max(1).min(max_page as usize);
    // safe: `page_size` is at most 100.
    let height = page_size as i64 + 2;
    Ok(PagedGeom {
        rect: WinRect {
            row: ((vp.height - height) / 2).max(1),
            col: ((vp.width - width) / 2).max(0),
            width,
            height,
        },
        page_size,
        // safe: `width` is positive and clamped to viewport columns.
        width: width as usize,
    })
}

/// Pad `page_rows` to exactly `page_size` lines and append a horizontal divider and footer.
pub fn render_paged_frame(
    mut page_rows: Vec<StyledLine>,
    range: PageRange,
    page_size: usize,
    width: usize,
    hints: &str,
) -> Vec<StyledLine> {
    while page_rows.len() < page_size {
        page_rows.push(StyledLine::plain(""));
    }
    page_rows.truncate(page_size);
    page_rows.push(StyledLine::styled("─".repeat(width), "FloatBorder"));

    let page_info = format!(" Page {}/{}", range.page + 1, range.total_pages);
    let gap = width
        .saturating_sub(page_info.chars().count() + hints.chars().count())
        .max(1);
    page_rows.push(
        StyledLine::empty()
            .push_styled(page_info, "Special")
            .push_plain(" ".repeat(gap))
            .push_styled(hints, "Comment"),
    );
    page_rows
}

/// Configuration for opening a [`PagedList`] floating picker.
#[derive(Debug, Clone)]
pub struct PagedListOpts {
    pub title: String,
    pub hints: String,
    pub width: i64,
    pub page_size: usize,
    pub initial_index: usize,
    pub namespace: &'static str,
}

impl Default for PagedListOpts {
    fn default() -> Self {
        Self {
            title: String::new(),
            hints: "j/k move  h/l page  <CR> select  q esc ".to_string(),
            width: DEFAULT_LIST_WIDTH,
            page_size: DEFAULT_PAGE_SIZE,
            initial_index: 0,
            namespace: "nvim_core_paged_list",
        }
    }
}

impl PagedListOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn with_hints(mut self, hints: impl Into<String>) -> Self {
        self.hints = hints.into();
        self
    }

    pub fn with_width(mut self, width: i64) -> Self {
        self.width = width;
        self
    }

    pub fn with_page_size(mut self, page_size: usize) -> Self {
        self.page_size = page_size;
        self
    }

    pub fn with_initial_index(mut self, idx: usize) -> Self {
        self.initial_index = idx;
        self
    }

    pub fn with_namespace(mut self, namespace: &'static str) -> Self {
        self.namespace = namespace;
        self
    }
}

struct PagedListInner {
    total: usize,
    page: usize,
    cursor: usize,
    hints: String,
    saved_cursor: Option<String>,
    closed: bool,
}

type RowRenderer = Rc<dyn Fn(usize, bool, usize) -> StyledLine>;

/// Fixed-size paginated floating list dialog with built-in navigation and cursor restoration.
#[derive(Clone)]
pub struct PagedList {
    popup: Popup,
    geom: PagedGeom,
    inner: Rc<RefCell<PagedListInner>>,
    renderer: RowRenderer,
}

impl PagedList {
    /// Open a new paginated list popup. `render_row(global_index, is_selected, width)` renders each row.
    pub fn open<F>(lua: &Lua, opts: PagedListOpts, total: usize, render_row: F) -> LuaResult<Self>
    where
        F: Fn(usize, bool, usize) -> StyledLine + 'static,
    {
        let geom = compute_paged_geom(lua, opts.width, opts.page_size)?;
        let saved_cursor = hide_cursor(lua).ok().flatten();
        let mut popup_opts = PopupOpts::default().focus(true).cursorline(true);
        if !opts.title.is_empty() {
            popup_opts = popup_opts.with_title(opts.title);
        }
        popup_opts.namespace = opts.namespace;
        let popup = Popup::open(lua, geom.rect, popup_opts)?;

        let init_idx = if total == 0 {
            0
        } else {
            opts.initial_index.min(total - 1)
        };
        let init_page = init_idx / geom.page_size;
        let init_cursor = init_idx % geom.page_size;

        let list = Self {
            popup,
            geom,
            inner: Rc::new(RefCell::new(PagedListInner {
                total,
                page: init_page,
                cursor: init_cursor,
                hints: opts.hints,
                saved_cursor,
                closed: false,
            })),
            renderer: Rc::new(render_row),
        };

        list.refresh(lua)?;

        for (lhs, delta) in [("j", 1isize), ("<Down>", 1), ("k", -1), ("<Up>", -1)] {
            let this = list.clone();
            list.popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    {
                        let mut st = this.inner.borrow_mut();
                        let next = step_selection(
                            st.total,
                            st.page,
                            st.cursor,
                            this.geom.page_size,
                            delta,
                        );
                        st.page = next.page;
                        st.cursor = next.cursor;
                    }
                    this.refresh(lua)
                })?,
            )?;
        }

        for (lhs, delta) in [
            ("l", 1isize),
            ("<Right>", 1),
            ("]", 1),
            ("<PageDown>", 1),
            ("h", -1),
            ("<Left>", -1),
            ("[", -1),
            ("<PageUp>", -1),
        ] {
            let this = list.clone();
            list.popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    {
                        let mut st = this.inner.borrow_mut();
                        let next =
                            step_page(st.total, st.page, st.cursor, this.geom.page_size, delta);
                        st.page = next.page;
                        st.cursor = next.cursor;
                    }
                    this.refresh(lua)
                })?,
            )?;
        }

        {
            let this = list.clone();
            list.popup.bind_keymap(
                lua,
                "n",
                "gg",
                lua.create_function(move |lua, ()| {
                    this.inner.borrow_mut().cursor = 0;
                    this.refresh(lua)
                })?,
            )?;
        }
        {
            let this = list.clone();
            list.popup.bind_keymap(
                lua,
                "n",
                "G",
                lua.create_function(move |lua, ()| {
                    {
                        let mut st = this.inner.borrow_mut();
                        let range = paginate(st.total, st.page, this.geom.page_size);
                        st.cursor = range.end.saturating_sub(range.start).saturating_sub(1);
                    }
                    this.refresh(lua)
                })?,
            )?;
        }

        for lhs in ["q", "<Esc>"] {
            let this = list.clone();
            list.popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| this.close(lua))?,
            )?;
        }

        let api = nvim::api(lua)?;
        let group = api.create_augroup(lua, opts.namespace, true)?;
        let leave_opts = lua.create_table_with_capacity(0, 4)?;
        leave_opts.set("group", group)?;
        leave_opts.set("buffer", list.popup.buf)?;
        leave_opts.set("once", true)?;
        let this_leave = list.clone();
        leave_opts.set(
            "callback",
            lua.create_function(move |lua, ()| this_leave.close(lua))?,
        )?;
        api.create_autocmd("BufLeave", &leave_opts)?;
        Ok(list)
    }

    /// Return the currently selected global 0-based index, if any item exists.
    pub fn selected_index(&self) -> Option<usize> {
        let st = self.inner.borrow();
        if st.total == 0 {
            return None;
        }
        let range = paginate(st.total, st.page, self.geom.page_size);
        let page_len = range.end.saturating_sub(range.start);
        if page_len == 0 {
            return None;
        }
        Some(range.start + clamp_cursor(st.cursor, page_len))
    }

    /// Update the total item count (e.g. after mutating the backing list) and redraw.
    pub fn set_total(&self, lua: &Lua, total: usize) -> LuaResult<()> {
        {
            let mut st = self.inner.borrow_mut();
            st.total = total;
            let range = paginate(st.total, st.page, self.geom.page_size);
            st.page = range.page;
            st.cursor = clamp_cursor(st.cursor, range.end.saturating_sub(range.start));
        }
        self.refresh(lua)
    }

    /// Redraw the current page and place the window cursor on the active row.
    pub fn refresh(&self, lua: &Lua) -> LuaResult<()> {
        let (total, page, cursor, hints) = {
            let st = self.inner.borrow();
            (st.total, st.page, st.cursor, st.hints.clone())
        };
        let range = paginate(total, page, self.geom.page_size);
        let page_len = range.end.saturating_sub(range.start);
        let cur = clamp_cursor(cursor, page_len);
        let mut rows = Vec::with_capacity(page_len);
        for offset in 0..page_len {
            rows.push((self.renderer)(
                range.start + offset,
                offset == cur,
                self.geom.width,
            ));
        }
        let lines = render_paged_frame(rows, range, self.geom.page_size, self.geom.width, &hints);
        let cursor_row = if page_len == 0 { 1 } else { cur + 1 };
        let view = PaneView::from_lines(lines).with_cursor_row(cursor_row);
        self.popup.set_view(lua, &view)
    }

    /// Bind an extra buffer-local normal-mode keymap on the list popup.
    pub fn bind_action(&self, lua: &Lua, lhs: &str, callback: LuaFunction) -> LuaResult<()> {
        self.popup.bind_keymap(lua, "n", lhs, callback)
    }

    /// Close the popup and restore the previous `guicursor`.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        let saved = {
            let mut st = self.inner.borrow_mut();
            if st.closed {
                return Ok(());
            }
            st.closed = true;
            st.saved_cursor.take()
        };
        restore_cursor(lua, &saved);
        self.popup.close(lua)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paginate_and_step_helpers_handle_boundaries() {
        let empty = paginate(0, 2, 10);
        assert_eq!(empty.total_pages, 1);
        assert_eq!(empty.start, 0);
        assert_eq!(empty.end, 0);

        let next = step_selection(25, 0, 9, 10, 1);
        assert_eq!(next, PagedCursor { page: 1, cursor: 0 });
        let prev = step_selection(25, 1, 0, 10, -1);
        assert_eq!(prev, PagedCursor { page: 0, cursor: 9 });
        let wrap = step_selection(25, 0, 0, 10, -1);
        assert_eq!(wrap, PagedCursor { page: 2, cursor: 4 });

        let p_last = step_page(25, 1, 8, 10, 1);
        assert_eq!(p_last, PagedCursor { page: 2, cursor: 4 });
    }

    #[test]
    fn truncate_ellipsis_respects_char_limit() {
        assert_eq!(truncate_ellipsis("short", 10), "short");
        assert_eq!(truncate_ellipsis("abcdefghij", 6), "abcde…");
        assert_eq!(truncate_ellipsis("abc", 1), "…");
        assert_eq!(truncate_ellipsis("abc", 0), "");
    }
}
