//! Extmark rendering, highlight caching, and commands for `color`.

use std::collections::HashSet;

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::components::Toast;

use crate::{
    ColorPlugin,
    core::{ColorFormat, Rgb, convert_color_at_col, scan_colors},
};

const NS_NAME: &str = "nvim_core_color";
const MAX_FULL_SCAN_LINES: i64 = 1500;

#[derive(Default)]
struct ColorState {
    setup_done: bool,
    ns: Option<i64>,
    defined_hls: HashSet<String>,
}

fn ensure_ns(lua: &Lua) -> LuaResult<i64> {
    if let Some(ns) = nvim::state_ref::<ColorState>(lua)?.ns {
        return Ok(ns);
    }
    let ns = nvim::api(lua)?.create_namespace(NS_NAME)?;
    nvim::state_mut::<ColorState>(lua)?.ns = Some(ns);
    Ok(ns)
}

fn normal_bg(lua: &Lua) -> Rgb {
    let Ok(api) = nvim::api(lua) else {
        return Rgb::DEFAULT_DARK_BG;
    };
    let Ok(opts) = lua.create_table_with_capacity(0, 2) else {
        return Rgb::DEFAULT_DARK_BG;
    };
    let _ = opts.set("name", "Normal");
    let _ = opts.set("link", false);
    let Ok(hl) = api.get_hl(0, &opts) else {
        return Rgb::DEFAULT_DARK_BG;
    };
    let Ok(Some(bg)) = hl.get::<Option<u32>>("bg") else {
        return Rgb::DEFAULT_DARK_BG;
    };
    // safe: bit shifts mask every channel to `0..=255`.
    Rgb {
        r: ((bg >> 16) & 0xff) as u8,
        g: ((bg >> 8) & 0xff) as u8,
        b: (bg & 0xff) as u8,
    }
}

fn ensure_hl_group(lua: &Lua, mode: &str, rgb: Rgb, hex: &str) -> LuaResult<String> {
    let prefix = match mode {
        "background" => "Bg",
        "foreground" => "Fg",
        _ => "Vt",
    };
    let group = format!("NvimCoreColor_{prefix}_{}", rgb.to_key());
    if nvim::state_ref::<ColorState>(lua)?
        .defined_hls
        .contains(&group)
    {
        return Ok(group);
    }

    let spec = lua.create_table_with_capacity(0, 2)?;
    match mode {
        "background" => {
            spec.set("bg", hex)?;
            spec.set("fg", rgb.contrast_fg())?;
        }
        _ => {
            spec.set("fg", hex)?;
        }
    }
    let _ = nvim::api(lua)?.set_hl(0, &group, &spec);
    nvim::state_mut::<ColorState>(lua)?
        .defined_hls
        .insert(group.clone());
    Ok(group)
}

pub fn refresh_buf(lua: &Lua, buf: i64) -> LuaResult<()> {
    let ns = ensure_ns(lua)?;
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf).unwrap_or(false) {
        return Ok(());
    }
    let settings = ColorPlugin::settings(lua);
    if !settings.get(crate::keys::ENABLED) {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        return Ok(());
    }
    let buftype = api.get_buf_option_str(lua, buf, "buftype")?;
    if !buftype.is_empty() {
        let _ = api.buf_clear_namespace(buf, ns, 0, -1);
        return Ok(());
    }
    let total = api.buf_line_count(buf)?;
    let scan_end = total.min(MAX_FULL_SCAN_LINES);
    let lines = api.buf_get_lines(buf, 0, scan_end, false)?;
    let mode = settings.get(crate::keys::MODE);
    let bg = normal_bg(lua);

    let _ = api.buf_clear_namespace(buf, ns, 0, -1);
    for (row_idx, line) in lines.iter().enumerate() {
        let matches = scan_colors(line, bg);
        if matches.is_empty() {
            continue;
        }
        // safe: `row_idx` is bounded by `MAX_FULL_SCAN_LINES`.
        let row = row_idx as i64;
        for m in matches {
            let group = ensure_hl_group(lua, &mode, m.rgb, &m.hex)?;
            // safe: byte offsets are bounded by line length.
            let col_start = m.col_start as i64;
            // safe: byte offsets are bounded by line length.
            let col_end = m.col_end as i64;
            match mode.as_str() {
                "background" | "foreground" => {
                    let _ = api.buf_set_extmark(lua, buf, ns, row, col_start, col_end, &group);
                }
                _ => {
                    let _ = api.buf_set_inline_extmark(lua, buf, ns, row, col_start, "■ ", &group);
                }
            }
        }
    }
    Ok(())
}

pub fn refresh_all(lua: &Lua) -> LuaResult<()> {
    let bufs = nvim::api(lua)?.list_bufs()?;
    for buf in bufs {
        let _ = refresh_buf(lua, buf);
    }
    Ok(())
}

pub fn cmd_toggle(lua: &Lua) -> LuaResult<()> {
    let next = !ColorPlugin::settings(lua).get(crate::keys::ENABLED);
    ColorPlugin::settings(lua).set(crate::keys::ENABLED, next, true)?;
    let state = if next { "enabled" } else { "disabled" };
    Toast::info(lua, &format!("Color preview {state}"))
}

pub fn cmd_mode(lua: &Lua, arg: Option<String>) -> LuaResult<()> {
    let current = ColorPlugin::settings(lua).get(crate::keys::MODE);
    let next = match arg.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some("virtual") => "virtual",
        Some("background") => "background",
        Some("foreground") => "foreground",
        Some(other) => {
            return Toast::warn(
                lua,
                &format!("Unknown mode '{other}' (use virtual|background|foreground)"),
            );
        }
        None => match current.as_str() {
            "virtual" => "background",
            "background" => "foreground",
            _ => "virtual",
        },
    };
    ColorPlugin::settings(lua).set(crate::keys::MODE, next.to_string(), true)?;
    Toast::info(lua, &format!("Color preview mode -> {next}"))
}

pub fn cmd_convert(lua: &Lua, arg: Option<String>) -> LuaResult<()> {
    let target = match arg.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some("hex") => Some(ColorFormat::Hex),
        Some("rgb") => Some(ColorFormat::Rgb),
        Some("hsl") => Some(ColorFormat::Hsl),
        Some(other) => {
            return Toast::warn(lua, &format!("Unknown format '{other}' (use hex|rgb|hsl)"));
        }
        None => None,
    };

    let api = nvim::api(lua)?;
    let win = api.get_current_win()?;
    let buf = api.get_current_buf()?;
    let pos = api.win_get_cursor(win)?;
    let row0 = pos.row.saturating_sub(1);
    let col = usize::try_from(pos.col).unwrap_or(0);
    let lines = api.buf_get_lines(buf, row0, row0 + 1, false)?;
    let Some(line) = lines.first() else {
        return Ok(());
    };
    let bg = normal_bg(lua);
    let Some(replaced) = convert_color_at_col(line, col, bg, target) else {
        return Toast::info(lua, "No color literal under cursor");
    };
    let mut updated = String::with_capacity(line.len() + replaced.text.len());
    updated.push_str(&line[..replaced.col_start]);
    updated.push_str(&replaced.text);
    updated.push_str(&line[replaced.col_end..]);
    api.buf_set_lines(buf, row0, row0 + 1, false, vec![updated])?;
    Toast::info(lua, &format!("Converted -> {}", replaced.text))
}

pub fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<ColorState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let _ = ensure_ns(lua)?;
    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreColor", true)?;

    let buf_opts = lua.create_table_with_capacity(0, 2)?;
    buf_opts.set("group", group)?;
    buf_opts.set(
        "callback",
        lua.create_function(|lua, ev: LuaTable| {
            let buf: i64 = ev.get("buf")?;
            let _ = refresh_buf(lua, buf);
            Ok(())
        })?,
    )?;
    for event in ["BufEnter", "BufWritePost", "TextChanged", "TextChangedI"] {
        api.create_autocmd(event, &buf_opts)?;
    }

    let cs_opts = lua.create_table_with_capacity(0, 2)?;
    cs_opts.set("group", group)?;
    cs_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            nvim::state_mut::<ColorState>(lua)?.defined_hls.clear();
            let _ = refresh_all(lua);
            Ok(())
        })?,
    )?;
    api.create_autocmd("ColorScheme", &cs_opts)?;

    let cfg_opts = lua.create_table_with_capacity(0, 3)?;
    cfg_opts.set("group", group)?;
    cfg_opts.set(
        "pattern",
        format!("NvimCoreSettingsChanged_{}", crate::PLUGIN_ID),
    )?;
    cfg_opts.set(
        "callback",
        lua.create_function(|lua, ()| {
            nvim::state_mut::<ColorState>(lua)?.defined_hls.clear();
            let _ = refresh_all(lua);
            Ok(())
        })?,
    )?;
    api.create_autocmd("User", &cfg_opts)?;

    let cur = api.get_current_buf()?;
    drop(api);
    let _ = refresh_buf(lua, cur);
    Ok(())
}
