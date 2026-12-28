//! Non-focus-stealing notification toast component (`Toast`) built on [`Popup`].
//!
//! Supports severity levels (`Info` / `Success` / `Warn` / `Error`), configurable screen
//! positions (defaults to top-right), stacking without overlap, and auto-dismiss via
//! `vim.defer_fn`.

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::popup::{Popup, PopupOpts, viewport_rect},
    layout::WinRect,
    renderer::PaneView,
};

/// Visual severity level for a [`Toast`] notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToastLevel {
    #[default]
    Info,
    Success,
    Warn,
    Error,
}

impl ToastLevel {
    fn default_title(self) -> &'static str {
        match self {
            Self::Info => "Info",
            Self::Success => "Success",
            Self::Warn => "Warning",
            Self::Error => "Error",
        }
    }

    fn hl_group(self) -> &'static str {
        match self {
            Self::Info => "DiagnosticInfo",
            Self::Success => "DiagnosticOk",
            Self::Warn => "DiagnosticWarn",
            Self::Error => "DiagnosticError",
        }
    }
}

/// Screen corner/anchor where a [`Toast`] notification appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToastPosition {
    #[default]
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
    TopCenter,
}

/// Configuration options for displaying a [`Toast`].
#[derive(Debug, Clone)]
pub struct ToastOpts {
    pub level: ToastLevel,
    pub position: ToastPosition,
    pub title: Option<String>,
    pub timeout_ms: u64,
    pub max_width: i64,
}

impl Default for ToastOpts {
    fn default() -> Self {
        Self {
            level: ToastLevel::Info,
            position: ToastPosition::TopRight,
            title: None,
            timeout_ms: 3000,
            max_width: 38,
        }
    }
}

impl ToastOpts {
    pub fn with_level(mut self, level: ToastLevel) -> Self {
        self.level = level;
        self
    }

    pub fn with_position(mut self, position: ToastPosition) -> Self {
        self.position = position;
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    pub fn with_max_width(mut self, max_width: i64) -> Self {
        self.max_width = max_width.max(16);
        self
    }
}

struct ActiveToast {
    id: u64,
    popup: Popup,
    position: ToastPosition,
    width: i64,
    height: i64,
}

#[derive(Default)]
struct ToastState {
    next_id: u64,
    active: Vec<ActiveToast>,
}

struct WrappedTail {
    text: String,
    len: usize,
}

fn push_long_token(out: &mut Vec<String>, token: &str, limit: usize) -> WrappedTail {
    let mut current = String::new();
    let mut count = 0usize;
    for ch in token.chars() {
        if count >= limit {
            out.push(current);
            current = String::new();
            count = 0;
        }
        current.push(ch);
        count += 1;
    }
    WrappedTail {
        text: current,
        len: count,
    }
}

fn wrap_message(message: &str, max_content_w: usize) -> Vec<String> {
    let limit = max_content_w.max(12);
    let mut out = Vec::new();
    for raw_line in message.lines() {
        if raw_line.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut count = 0usize;
        for word in raw_line.split_whitespace() {
            let word_len = word.chars().count();
            if count == 0 {
                if word_len <= limit {
                    current.push_str(word);
                    count = word_len;
                } else {
                    let tail = push_long_token(&mut out, word, limit);
                    current = tail.text;
                    count = tail.len;
                }
            } else if count + 1 + word_len <= limit {
                current.push(' ');
                current.push_str(word);
                count += 1 + word_len;
            } else {
                out.push(current);
                if word_len <= limit {
                    current = word.to_string();
                    count = word_len;
                } else {
                    let tail = push_long_token(&mut out, word, limit);
                    current = tail.text;
                    count = tail.len;
                }
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn compute_rect(
    screen_w: i64,
    screen_h: i64,
    position: ToastPosition,
    width: i64,
    height: i64,
    offset_y: i64,
) -> WinRect {
    let margin_x = 2;
    let margin_top = 1;
    let margin_bottom = 1;
    let border_w = 2;

    let col = match position {
        ToastPosition::TopRight | ToastPosition::BottomRight => {
            (screen_w - width - border_w - margin_x).max(0)
        }
        ToastPosition::TopLeft | ToastPosition::BottomLeft => margin_x,
        ToastPosition::TopCenter => ((screen_w - width - border_w) / 2).max(0),
    };
    let row = match position {
        ToastPosition::TopRight | ToastPosition::TopLeft | ToastPosition::TopCenter => {
            (margin_top + offset_y).min((screen_h - height - 2).max(0))
        }
        ToastPosition::BottomRight | ToastPosition::BottomLeft => {
            (screen_h - margin_bottom - offset_y - height - 2).max(0)
        }
    };

    WinRect {
        row,
        col,
        width,
        height,
    }
}

fn relayout_position(lua: &Lua, position: ToastPosition) -> LuaResult<()> {
    let vp = viewport_rect(lua)?;
    let (screen_w, screen_h) = (vp.width, vp.height);

    let items: Vec<(Popup, i64, i64)> = {
        let st = nvim::state_ref::<ToastState>(lua)?;
        st.active
            .iter()
            .filter(|t| t.position == position)
            .map(|t| (t.popup.clone(), t.width, t.height))
            .collect()
    };

    let mut offset_y = 0i64;
    for (popup, width, height) in items {
        let rect = compute_rect(screen_w, screen_h, position, width, height, offset_y);
        popup.set_rect(lua, rect)?;
        // Each toast occupies `height` content rows + 2 border rows + 1 gap row.
        offset_y += height + 3;
    }
    Ok(())
}

fn dismiss(lua: &Lua, id: u64) -> LuaResult<()> {
    let removed = {
        let mut st = nvim::state_mut::<ToastState>(lua)?;
        let pos = st.active.iter().position(|t| t.id == id);
        pos.map(|idx| st.active.remove(idx))
    };
    if let Some(toast) = removed {
        toast.popup.close(lua)?;
        relayout_position(lua, toast.position)?;
    }
    Ok(())
}

/// Format a compact Unicode progress bar (`[██████░░░░░░]`).
pub fn format_progress_bar(done: usize, total: usize, width: usize) -> String {
    let w = width.max(4);
    let filled = if total == 0 {
        0
    } else {
        (done.min(total) * w) / total
    };
    let empty = w.saturating_sub(filled);
    let mut out = String::with_capacity(w * 3 + 2);
    out.push('[');
    for _ in 0..filled {
        out.push('█');
    }
    for _ in 0..empty {
        out.push('░');
    }
    out.push(']');
    out
}

/// Handle to an active [`Toast`] that can be updated in place (e.g. for live progress bars).
#[derive(Debug, Clone)]
pub struct ToastHandle {
    id: u64,
    position: ToastPosition,
    width: i64,
}

impl ToastHandle {
    /// Update the message text and highlight level in place.
    pub fn update(&self, lua: &Lua, message: &str, level: ToastLevel) -> LuaResult<()> {
        let vp = viewport_rect(lua)?;
        let content_limit = usize::try_from((self.width - 2).max(12)).unwrap_or(36);
        let wrapped = wrap_message(message, content_limit);
        let max_h = (vp.height / 2).max(1);
        // safe: capped to `max_h <= vp.height / 2`.
        let height = (wrapped.len() as i64).clamp(1, max_h);

        let popup = {
            let mut st = nvim::state_mut::<ToastState>(lua)?;
            let Some(entry) = st.active.iter_mut().find(|t| t.id == self.id) else {
                return Ok(());
            };
            entry.height = height;
            entry.popup.clone()
        };

        let hl = level.hl_group();
        let styled_lines: Vec<StyledLine> = wrapped
            .into_iter()
            .map(|line| StyledLine::styled(format!(" {line}"), hl))
            .collect();
        popup.set_view(lua, &PaneView::from_lines(styled_lines))?;
        relayout_position(lua, self.position)
    }

    /// Update the toast with a final message/level and schedule auto-dismiss.
    pub fn finish(
        &self,
        lua: &Lua,
        message: &str,
        level: ToastLevel,
        timeout_ms: u64,
    ) -> LuaResult<()> {
        self.update(lua, message, level)?;
        if timeout_ms > 0 {
            let id = self.id;
            let cb = lua.create_function(move |lua, ()| {
                let _ = dismiss(lua, id);
                Ok(())
            })?;
            nvim::api(lua)?.defer_fn(cb, timeout_ms)?;
        }
        Ok(())
    }

    /// Dismiss this toast immediately.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        dismiss(lua, self.id)
    }
}

/// Non-blocking floating notification popup.
pub struct Toast;

impl Toast {
    /// Open a persistent/updatable notification toast and return its [`ToastHandle`].
    pub fn show_handle(lua: &Lua, message: &str, opts: ToastOpts) -> LuaResult<ToastHandle> {
        let vp = viewport_rect(lua)?;
        let (screen_w, screen_h) = (vp.width, vp.height);

        let width = opts.max_width.min((screen_w - 6).max(16)).max(16);
        let content_limit = usize::try_from((width - 2).max(12)).unwrap_or(40);
        let wrapped = wrap_message(message, content_limit);
        let title = opts
            .title
            .unwrap_or_else(|| opts.level.default_title().to_string());

        let max_h = (screen_h / 2).max(1);
        // safe: capped to `max_h <= screen_h / 2`.
        let height = (wrapped.len() as i64).clamp(1, max_h);

        let initial_rect = compute_rect(screen_w, screen_h, opts.position, width, height, 0);
        let mut popup_opts = PopupOpts::default().with_title(title).focus(false);
        popup_opts.namespace = "nvim_core_toast";
        let popup = Popup::open(lua, initial_rect, popup_opts)?;

        let hl = opts.level.hl_group();
        let styled_lines: Vec<StyledLine> = wrapped
            .into_iter()
            .map(|line| StyledLine::styled(format!(" {line}"), hl))
            .collect();
        popup.set_view(lua, &PaneView::from_lines(styled_lines))?;

        let id = {
            let mut st = nvim::state_mut::<ToastState>(lua)?;
            st.next_id = st.next_id.saturating_add(1);
            let id = st.next_id;
            st.active.push(ActiveToast {
                id,
                popup,
                position: opts.position,
                width,
                height,
            });
            id
        };

        relayout_position(lua, opts.position)?;

        if opts.timeout_ms > 0 {
            let cb = lua.create_function(move |lua, ()| {
                let _ = dismiss(lua, id);
                Ok(())
            })?;
            nvim::api(lua)?.defer_fn(cb, opts.timeout_ms)?;
        }
        Ok(ToastHandle {
            id,
            position: opts.position,
            width,
        })
    }

    /// Show a notification toast with explicit [`ToastOpts`].
    pub fn show(lua: &Lua, message: &str, opts: ToastOpts) -> LuaResult<()> {
        let _ = Self::show_handle(lua, message, opts)?;
        Ok(())
    }

    pub fn info(lua: &Lua, message: &str) -> LuaResult<()> {
        Self::show(
            lua,
            message,
            ToastOpts::default().with_level(ToastLevel::Info),
        )
    }

    pub fn success(lua: &Lua, message: &str) -> LuaResult<()> {
        Self::show(
            lua,
            message,
            ToastOpts::default().with_level(ToastLevel::Success),
        )
    }

    pub fn warn(lua: &Lua, message: &str) -> LuaResult<()> {
        Self::show(
            lua,
            message,
            ToastOpts::default().with_level(ToastLevel::Warn),
        )
    }

    pub fn error(lua: &Lua, message: &str) -> LuaResult<()> {
        Self::show(
            lua,
            message,
            ToastOpts::default().with_level(ToastLevel::Error),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_position_is_top_right() {
        assert_eq!(ToastOpts::default().position, ToastPosition::TopRight);
        assert_eq!(ToastOpts::default().level, ToastLevel::Info);
    }

    #[test]
    fn compute_rect_anchors_top_right_and_stacks() {
        let r1 = compute_rect(100, 30, ToastPosition::TopRight, 30, 1, 0);
        let r2 = compute_rect(100, 30, ToastPosition::TopRight, 30, 1, 4);
        assert_eq!(r1.col, 66);
        assert_eq!(r1.row, 1);
        assert_eq!(r2.row, 5);
    }

    #[test]
    fn wrap_message_splits_long_lines() {
        let wrapped = wrap_message("1234567890123456", 12);
        assert_eq!(wrapped, vec!["123456789012", "3456"]);
    }

    #[test]
    fn wrap_message_preserves_word_boundaries() {
        let wrapped = wrap_message("treesitter: installed rust", 18);
        assert_eq!(wrapped, vec!["treesitter:", "installed rust"]);
    }

    #[test]
    fn format_progress_bar_renders_expected_ratio() {
        assert_eq!(format_progress_bar(0, 10, 10), "[░░░░░░░░░░]");
        assert_eq!(format_progress_bar(5, 10, 10), "[█████░░░░░]");
        assert_eq!(format_progress_bar(10, 10, 10), "[██████████]");
    }
}
