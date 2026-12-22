//! Reusable modal integer stepper/picker dialog (`NumberPicker`) built on [`Popup`].

use std::{cell::Cell, rc::Rc};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;

use crate::{
    components::{
        input::{Input, InputOpts},
        popup::{Popup, PopupOpts, hide_cursor, restore_cursor, viewport_rect},
        toast::Toast,
    },
    layout::WinRect,
    renderer::PaneView,
};

const FOOTER_HINT: &str = " h/l ±1  H/L ±5  i input  <CR> save  q esc";

/// Configuration options for opening a [`NumberPicker`] dialog.
#[derive(Debug, Clone)]
pub struct NumberPickerOpts {
    pub title: String,
    pub value: i64,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub step: i64,
    pub fast_step: i64,
    pub namespace: &'static str,
}

impl Default for NumberPickerOpts {
    fn default() -> Self {
        Self {
            title: "Number".to_string(),
            value: 0,
            min: None,
            max: None,
            step: 1,
            fast_step: 5,
            namespace: "nvim_core_number_picker",
        }
    }
}

impl NumberPickerOpts {
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn with_value(mut self, value: i64) -> Self {
        self.value = value;
        self
    }

    pub fn with_bounds(mut self, min: Option<i64>, max: Option<i64>) -> Self {
        self.min = min;
        self.max = max;
        self
    }
}

/// Handle to an open [`NumberPicker`] floating dialog.
#[derive(Debug, Clone)]
pub struct NumberPicker {
    popup: Popup,
}

fn clamp_value(value: i64, min: Option<i64>, max: Option<i64>) -> i64 {
    let mut out = value;
    if let Some(lo) = min {
        out = out.max(lo);
    }
    if let Some(hi) = max {
        out = out.min(hi);
    }
    out
}

fn range_label(min: Option<i64>, max: Option<i64>) -> String {
    match (min, max) {
        (Some(lo), Some(hi)) => format!("Range: {lo} .. {hi}"),
        (Some(lo), None) => format!("Min: {lo}"),
        (None, Some(hi)) => format!("Max: {hi}"),
        (None, None) => "Any integer".to_string(),
    }
}

fn compute_rect(lua: &Lua, title: &str) -> LuaResult<WinRect> {
    let vp = viewport_rect(lua)?;
    let content_w = FOOTER_HINT
        .chars()
        .count()
        .max(title.chars().count() + 6)
        .max(42)
        + 2;
    let max_w = usize::try_from((vp.width - 4).max(36)).unwrap_or(60);
    // safe: clamped to `36..=max_w` where `max_w <= vp.width`.
    let width = content_w.clamp(36, max_w) as i64;
    let height = 4;
    Ok(WinRect {
        row: ((vp.height - height) / 2).max(0),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    })
}

fn render_picker(
    lua: &Lua,
    popup: &Popup,
    value: i64,
    min: Option<i64>,
    max: Option<i64>,
) -> LuaResult<()> {
    let value_str = format!("  {value}  ");
    let control = StyledLine::plain("       ")
        .push_styled("[ - ]", "Comment")
        .push_styled("    ", "Normal")
        .push_styled(value_str, "Search")
        .push_styled("    ", "Normal")
        .push_styled("[ + ]", "Comment");
    let info = StyledLine::styled(format!("       {}", range_label(min, max)), "Comment");
    let view = PaneView::from_lines(vec![
        control,
        info,
        StyledLine::empty(),
        StyledLine::styled(FOOTER_HINT, "Comment"),
    ])
    .with_cursor_row(1);
    popup.set_view(lua, &view)
}

impl NumberPicker {
    /// Open a centered integer stepper dialog and invoke `on_confirm(value: integer)` on save.
    pub fn open(lua: &Lua, opts: NumberPickerOpts, on_confirm: LuaFunction) -> LuaResult<Self> {
        let rect = compute_rect(lua, &opts.title)?;
        let mut popup_opts = PopupOpts::default()
            .with_title(opts.title.clone())
            .focus(true)
            .cursorline(false);
        popup_opts.namespace = opts.namespace;
        let popup = Popup::open(lua, rect, popup_opts)?;

        let value = Rc::new(Cell::new(clamp_value(opts.value, opts.min, opts.max)));
        let closed = Rc::new(Cell::new(false));
        let prev_guicursor = hide_cursor(lua)?;
        let augroup = nvim::api(lua)?.create_augroup(
            lua,
            &format!("NvimCoreNumberPicker_{}", popup.buf),
            true,
        )?;

        render_picker(lua, &popup, value.get(), opts.min, opts.max)?;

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
            let value = Rc::clone(&value);
            let on_confirm = on_confirm.clone();
            lua.create_function(move |_, ()| {
                let current = value.get();
                close_fn.call::<()>(())?;
                on_confirm.call::<()>(current)
            })?
        };

        let bind_delta = |lhs: &str, delta: i64| -> LuaResult<()> {
            let popup_c = popup.clone();
            let value_c = Rc::clone(&value);
            let min = opts.min;
            let max = opts.max;
            popup.bind_keymap(
                lua,
                "n",
                lhs,
                lua.create_function(move |lua, ()| {
                    let next = clamp_value(value_c.get().saturating_add(delta), min, max);
                    value_c.set(next);
                    render_picker(lua, &popup_c, next, min, max)
                })?,
            )
        };
        let step = opts.step.max(1);
        let fast = opts.fast_step.max(step);
        for lhs in ["h", "-", "<Left>"] {
            bind_delta(lhs, -step)?;
        }
        for lhs in ["l", "+", "<Right>"] {
            bind_delta(lhs, step)?;
        }
        bind_delta("H", -fast)?;
        bind_delta("L", fast)?;

        {
            let close_fn = close_only.clone();
            let value_c = Rc::clone(&value);
            let title = opts.title.clone();
            let min = opts.min;
            let max = opts.max;
            let on_confirm_c = on_confirm.clone();
            popup.bind_keymap(
                lua,
                "n",
                "i",
                lua.create_function(move |lua, ()| {
                    let cur = value_c.get();
                    close_fn.call::<()>(())?;
                    let on_submit_cb = on_confirm_c.clone();
                    let submit = lua.create_function(move |lua, raw: String| {
                        let Ok(num) = raw.trim().parse::<i64>() else {
                            return Toast::warn(lua, "Expected an integer value");
                        };
                        if let Some(lo) = min {
                            if num < lo {
                                return Toast::warn(lua, &format!("Value must be >= {lo}"));
                            }
                        }
                        if let Some(hi) = max {
                            if num > hi {
                                return Toast::warn(lua, &format!("Value must be <= {hi}"));
                            }
                        }
                        on_submit_cb.call::<()>(num)
                    })?;
                    let _ = Input::prompt(
                        lua,
                        InputOpts::default()
                            .with_title(title.clone())
                            .with_default(cur.to_string()),
                        submit,
                    )?;
                    Ok(())
                })?,
            )?;
        }

        popup.bind_keymap(lua, "n", "<CR>", accept)?;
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
    fn clamp_value_respects_bounds() {
        assert_eq!(clamp_value(120, Some(40), Some(100)), 100);
        assert_eq!(clamp_value(10, Some(40), Some(100)), 40);
        assert_eq!(clamp_value(75, Some(40), Some(100)), 75);
        assert_eq!(clamp_value(-5, None, None), -5);
    }

    #[test]
    fn range_label_formats_all_variants() {
        assert_eq!(range_label(Some(40), Some(100)), "Range: 40 .. 100");
        assert_eq!(range_label(Some(5), None), "Min: 5");
        assert_eq!(range_label(None, Some(99)), "Max: 99");
        assert_eq!(range_label(None, None), "Any integer");
    }
}
