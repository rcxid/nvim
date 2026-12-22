//! Dual-pane floating window primitive implemented in Rust via `crate::nvim::NvimApi`.

use std::{cell::Cell, rc::Rc};

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};

const DEFAULT_WINHIGHLIGHT: &str = "NormalFloat:Normal,FloatBorder:Normal,FloatTitle:Title";

#[derive(Debug, Clone)]
struct LayoutOpts {
    left_title: Option<String>,
    right_title: Option<String>,
    width_ratio: f64,
    height_ratio: f64,
    left_ratio: f64,
    winhighlight: String,
}

fn normalize_ratio(value: Option<f64>, default: f64) -> f64 {
    match value {
        Some(r) if r.is_finite() => r.clamp(0.1, 1.0),
        _ => default,
    }
}

impl LayoutOpts {
    fn from_lua(opts: Option<&LuaTable>) -> LuaResult<Self> {
        let Some(tbl) = opts else {
            return Ok(Self {
                left_title: None,
                right_title: None,
                width_ratio: 0.8,
                height_ratio: 0.7,
                left_ratio: 0.52,
                winhighlight: DEFAULT_WINHIGHLIGHT.to_string(),
            });
        };

        Ok(Self {
            left_title: tbl.get("left_title")?,
            right_title: tbl.get("right_title")?,
            width_ratio: normalize_ratio(tbl.get("width_ratio")?, 0.8),
            height_ratio: normalize_ratio(tbl.get("height_ratio")?, 0.7),
            left_ratio: normalize_ratio(tbl.get("left_ratio")?, 0.52),
            winhighlight: tbl
                .get::<Option<String>>("winhighlight")?
                .unwrap_or_else(|| DEFAULT_WINHIGHLIGHT.to_string()),
        })
    }
}

struct WinRect {
    row: i64,
    col: i64,
    width: i64,
    height: i64,
}

struct PanePair<T> {
    left: T,
    right: T,
}

fn compute_rects(ui_w: i64, ui_h: i64, opts: &LayoutOpts) -> PanePair<WinRect> {
    let eff_h = (ui_h).max(10);
    // safe: ratios are normalized to finite 0.1..=1.0 and terminal dimensions fit well within i64/f64.
    let total_w = ((ui_w as f64 * opts.width_ratio).floor() as i64)
        .max(40)
        .min((ui_w - 4).max(40));
    // safe: same as above.
    let total_h = ((eff_h as f64 * opts.height_ratio).floor() as i64)
        .max(10)
        .min((eff_h - 4).max(10));

    let gap = 2;
    // safe: `total_w >= 40` and `left_ratio` is normalized to finite 0.1..=1.0.
    let left_w = (((total_w - gap) as f64 * opts.left_ratio).floor() as i64).max(20);
    let right_w = (total_w - gap - left_w).max(18);

    let row = ((eff_h - total_h) / 2).max(0);
    let col = ((ui_w - (left_w + gap + right_w)) / 2).max(0);

    let left = WinRect {
        row,
        col,
        width: left_w,
        height: total_h,
    };
    let right = WinRect {
        row,
        col: col + left_w + gap,
        width: right_w,
        height: total_h,
    };
    PanePair { left, right }
}

fn rect_to_cfg(lua: &Lua, rect: &WinRect, title: Option<&str>) -> LuaResult<LuaTable> {
    let cfg = lua.create_table_with_capacity(0, 9)?;
    cfg.set("relative", "editor")?;
    cfg.set("row", rect.row)?;
    cfg.set("col", rect.col)?;
    cfg.set("width", rect.width)?;
    cfg.set("height", rect.height)?;
    cfg.set("style", "minimal")?;
    cfg.set("border", "rounded")?;
    if let Some(t) = title {
        cfg.set("title", format!(" {t} "))?;
        cfg.set("title_pos", "left")?;
    }
    Ok(cfg)
}

fn compute_cfgs(lua: &Lua, opts: &LayoutOpts) -> LuaResult<PanePair<LuaTable>> {
    let api = nvim::api(lua)?;
    let ui_w = api.get_global_int(lua, "columns")?;
    let lines = api.get_global_int(lua, "lines")?;
    let cmdheight = api.get_global_int(lua, "cmdheight")?;
    drop(api);

    let ui_h = (lines - cmdheight - 1).max(10);
    let rects = compute_rects(ui_w, ui_h, opts);
    let left = rect_to_cfg(lua, &rects.left, opts.left_title.as_deref())?;
    let right = rect_to_cfg(lua, &rects.right, opts.right_title.as_deref())?;
    Ok(PanePair { left, right })
}

fn create_scratch_buf(lua: &Lua) -> LuaResult<i64> {
    let api = nvim::api(lua)?;
    let buf = api.create_buf(false, true)?;
    api.set_buf_option(lua, buf, "buftype", "nofile")?;
    api.set_buf_option(lua, buf, "bufhidden", "wipe")?;
    api.set_buf_option(lua, buf, "swapfile", false)?;
    api.set_buf_option(lua, buf, "modifiable", false)?;
    Ok(buf)
}

pub fn open(lua: &Lua, opts_tbl: Option<LuaTable>) -> LuaResult<LuaTable> {
    let opts = LayoutOpts::from_lua(opts_tbl.as_ref())?;
    let on_close: Option<LuaFunction> = match opts_tbl {
        Some(ref t) => t.get("on_close")?,
        None => None,
    };

    let left_buf = create_scratch_buf(lua)?;
    let right_buf = create_scratch_buf(lua)?;
    let cfgs = compute_cfgs(lua, &opts)?;

    let (left_win, right_win, ns, augroup) = {
        let api = nvim::api(lua)?;
        let lw = api.open_win(left_buf, true, &cfgs.left)?;
        let rw = api.open_win(right_buf, false, &cfgs.right)?;

        api.set_win_option(lua, lw, "cursorline", true)?;
        api.set_win_option(lua, lw, "wrap", false)?;
        api.set_win_option(lua, rw, "wrap", true)?;
        api.set_win_option(lua, rw, "cursorline", false)?;
        api.set_win_option(lua, lw, "winhighlight", opts.winhighlight.as_str())?;
        api.set_win_option(lua, rw, "winhighlight", opts.winhighlight.as_str())?;

        let ns = api.create_namespace(&format!("nvim_core_split_float_{left_buf}"))?;
        let ag = api.create_augroup(lua, &format!("NvimCoreSplitFloat_{left_buf}"), true)?;
        (lw, rw, ns, ag)
    };

    let closed = Rc::new(Cell::new(false));
    let handle = lua.create_table()?;
    handle.set("left_buf", left_buf)?;
    handle.set("right_buf", right_buf)?;
    handle.set("left_win", left_win)?;
    handle.set("right_win", right_win)?;
    handle.set("ns", ns)?;

    let closed_is_open = Rc::clone(&closed);
    handle.set(
        "is_open",
        lua.create_function(move |lua, ()| {
            if closed_is_open.get() {
                return Ok(false);
            }
            let api = nvim::api(lua)?;
            api.win_is_valid(left_win)
        })?,
    )?;

    let closed_close = Rc::clone(&closed);
    let on_close_fn = on_close;
    let close_fn = lua.create_function(move |lua, ()| {
        if closed_close.get() {
            return Ok(());
        }
        closed_close.set(true);

        {
            let api = nvim::api(lua)?;
            let _ = api.del_augroup_by_id(augroup);
            if api.win_is_valid(right_win).unwrap_or(false) {
                let _ = api.win_close(right_win, true);
            }
            if api.win_is_valid(left_win).unwrap_or(false) {
                let _ = api.win_close(left_win, true);
            }
        }

        if let Some(ref cb) = on_close_fn {
            cb.call::<()>(())?;
        }
        Ok(())
    })?;
    handle.set("close", close_fn.clone())?;

    handle.set(
        "set_lines",
        lua.create_function(
            move |lua, (side, lines, highlights): (String, Vec<String>, Option<LuaTable>)| {
                let buf = if side == "right" { right_buf } else { left_buf };
                let api = nvim::api(lua)?;
                if !api.buf_is_valid(buf)? {
                    return Ok(());
                }
                api.set_buf_option(lua, buf, "modifiable", true)?;
                api.buf_set_lines(buf, 0, -1, false, lines)?;
                api.set_buf_option(lua, buf, "modifiable", false)?;
                api.buf_clear_namespace(buf, ns, 0, -1)?;

                if let Some(hls) = highlights {
                    for entry in hls.sequence_values::<LuaTable>() {
                        let hl = entry?;
                        let line: i64 = hl.get("line")?;
                        let col_start: i64 = hl.get("col_start")?;
                        let col_end: i64 = hl.get("col_end")?;
                        let group: String = hl.get("group")?;
                        api.buf_set_extmark(lua, buf, ns, line, col_start, col_end, &group)?;
                    }
                }
                Ok(())
            },
        )?,
    )?;

    // VimResized relayout autocmd
    let closed_resize = Rc::clone(&closed);
    let opts_resize = opts;
    let resize_opts = lua.create_table_with_capacity(0, 2)?;
    resize_opts.set("group", augroup)?;
    resize_opts.set(
        "callback",
        lua.create_function(move |lua, ()| {
            if closed_resize.get() {
                return Ok(());
            }
            let cfgs = compute_cfgs(lua, &opts_resize)?;
            let api = nvim::api(lua)?;
            if api.win_is_valid(left_win)? {
                api.win_set_config(left_win, &cfgs.left)?;
            }
            if api.win_is_valid(right_win)? {
                api.win_set_config(right_win, &cfgs.right)?;
            }
            Ok(())
        })?,
    )?;
    nvim::api(lua)?.create_autocmd("VimResized", &resize_opts)?;

    // WinClosed linked teardown autocmd
    let win_closed_opts = lua.create_table_with_capacity(0, 2)?;
    win_closed_opts.set("group", augroup)?;
    win_closed_opts.set(
        "callback",
        lua.create_function(move |_, ev: LuaTable| {
            let matched: Option<String> = ev.get("match")?;
            if let Some(win_id) = matched.and_then(|s| s.parse::<i64>().ok()) {
                if win_id == left_win || win_id == right_win {
                    close_fn.call::<()>(())?;
                }
            }
            Ok(())
        })?,
    )?;
    nvim::api(lua)?.create_autocmd("WinClosed", &win_closed_opts)?;

    Ok(handle)
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("open", lua.create_function(open)?)?;
    Ok(tbl)
}

pub struct SplitFloatPlugin;

impl Plugin for SplitFloatPlugin {
    const NAME: &'static str = "split_float";

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        build(lua)
    }
}
