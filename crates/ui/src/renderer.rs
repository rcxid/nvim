//! Declarative Neovim buffer renderer powered by `nvim_core_types::render`.

use mlua::prelude::*;
use nvim_core_types::render::{StyledLine, render_lines};
use nvim_sdk::nvim;

/// Declarative description of a single pane (floating pane or sidebar buffer).
#[derive(Debug, Clone, Default)]
pub struct PaneView {
    pub lines: Vec<StyledLine>,
    pub filetype: Option<String>,
    /// 1-based target cursor row; `None` leaves the cursor unchanged.
    pub cursor_row: Option<usize>,
}

impl PaneView {
    pub fn from_lines(lines: Vec<StyledLine>) -> Self {
        Self {
            lines,
            filetype: None,
            cursor_row: None,
        }
    }

    pub fn with_filetype(mut self, filetype: impl Into<String>) -> Self {
        self.filetype = Some(filetype.into());
        self
    }

    pub fn with_cursor_row(mut self, row: usize) -> Self {
        self.cursor_row = Some(row);
        self
    }
}

/// Atomically render a [`PaneView`] into a Neovim buffer (and optionally move window cursor).
pub fn apply_pane_view(
    lua: &Lua,
    buf: i64,
    win: Option<i64>,
    ns: i64,
    view: &PaneView,
) -> LuaResult<()> {
    let rendered = render_lines(&view.lines);
    let line_count = rendered.lines.len();
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf)? {
        return Ok(());
    }

    api.set_buf_option(lua, buf, "modifiable", true)?;
    api.buf_set_lines(buf, 0, -1, false, rendered.lines)?;
    api.buf_clear_namespace(buf, ns, 0, -1)?;
    for span in rendered.highlights {
        // safe: Neovim buffer line indices and byte offsets fit well within i64.
        api.buf_set_extmark(
            lua,
            buf,
            ns,
            span.row as i64,
            span.col_start as i64,
            span.col_end as i64,
            &span.group,
        )?;
    }
    api.set_buf_option(lua, buf, "modifiable", false)?;

    if let Some(ft) = &view.filetype {
        api.set_buf_option(lua, buf, "filetype", ft.as_str())?;
    }

    if let (Some(win_id), Some(row)) = (win, view.cursor_row) {
        if line_count > 0 && api.win_is_valid(win_id)? {
            let clamped = row.clamp(1, line_count);
            // safe: `clamped` is in `1..=line_count`, which fits well within i64.
            api.win_set_cursor(lua, win_id, clamped as i64, 0)?;
        }
    }

    Ok(())
}
