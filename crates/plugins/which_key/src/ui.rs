//! Bottom floating keymap hint popup and `<leader>` drill-down loop for `which_key`.

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    components::{Popup, PopupOpts, Toast, truncate_ellipsis, viewport_rect},
    layout::WinRect,
    renderer::PaneView,
};

use crate::{
    WhichKeyPlugin,
    core::{HintEntry, RawMapping, collect_hints, has_exact_mapping},
};

#[derive(Default)]
struct WhichKeyState {
    setup_done: bool,
}

fn collect_normal_mappings(lua: &Lua, buf: i64) -> LuaResult<Vec<RawMapping>> {
    let api = nvim::api(lua)?;
    let mut all = Vec::new();
    for list in [api.get_keymap("n")?, api.buf_get_keymap(buf, "n")?] {
        for item in list {
            let Ok(lhs) = item.get::<String>("lhs") else {
                continue;
            };
            let norm = api.normalize_lhs(&lhs).unwrap_or(lhs);
            let desc = item
                .get::<Option<String>>("desc")
                .ok()
                .flatten()
                .unwrap_or_default();
            if !all.iter().any(|m: &RawMapping| m.lhs == norm) {
                all.push(RawMapping { lhs: norm, desc });
            }
        }
    }
    Ok(all)
}

fn render_grid(hints: &[HintEntry], columns: usize, width: usize) -> Vec<StyledLine> {
    let cols = columns.max(1);
    let cell_w = (width.saturating_sub(2)) / cols;
    let mut lines = Vec::new();

    for chunk in hints.chunks(cols) {
        let mut line = StyledLine::plain(" ");
        for entry in chunk {
            let key_display = truncate_ellipsis(&entry.key, 8);
            let key_len = key_display.chars().count();
            let desc_max = cell_w.saturating_sub(key_len + 5).max(6);
            let desc_display = truncate_ellipsis(&entry.label, desc_max);
            let used = key_len + 3 + desc_display.chars().count();
            let pad = cell_w.saturating_sub(used);

            line = line
                .push_styled(key_display, "Special")
                .push_styled(" → ", "Comment")
                .push_styled(
                    desc_display,
                    if entry.is_group { "Title" } else { "Normal" },
                );
            if pad > 0 {
                line = line.push_plain(" ".repeat(pad));
            }
        }
        lines.push(line);
    }

    if lines.is_empty() {
        lines.push(StyledLine::styled(" No matching keymaps", "Comment"));
    }
    lines
}

fn open_hint_popup(lua: &Lua, prefix: &[String], hints: &[HintEntry]) -> LuaResult<Popup> {
    let vp = viewport_rect(lua)?;
    let cols_raw = WhichKeyPlugin::settings(lua).get(crate::keys::COLUMNS);
    let cols = usize::try_from(cols_raw.clamp(1, 6)).unwrap_or(3);
    let width = (vp.width - 4).clamp(40, vp.width.max(40));
    // safe: `width` is positive and clamped to viewport columns.
    let lines = render_grid(hints, cols, width as usize);
    let height = i64::try_from(lines.len())
        .unwrap_or(1)
        .clamp(1, (vp.height / 2).max(3));
    let rect = WinRect {
        row: (vp.height - height - 1).max(1),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    };
    let title = format!("Keys: {}", prefix.join(""));
    let mut opts = PopupOpts::default().with_title(title).focus(false);
    opts.namespace = "nvim_core_which_key";
    let popup = Popup::open(lua, rect, opts)?;
    popup.set_view(lua, &PaneView::from_lines(lines))?;
    Ok(popup)
}

pub fn show_for_leader(lua: &Lua) -> LuaResult<()> {
    show_for_prefix(lua, "<leader>")
}

pub fn show_for_prefix(lua: &Lua, raw_prefix: &str) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let prefix_tok = api.normalize_lhs(raw_prefix)?;
    drop(api);

    let mappings = collect_normal_mappings(lua, buf)?;
    let mut prefix = vec![prefix_tok];

    loop {
        let hints = collect_hints(&mappings, &prefix);
        if hints.is_empty() {
            let seq = prefix.join("");
            if has_exact_mapping(&mappings, &prefix) {
                let _ = nvim::api(lua)?.feedkeys(&seq, "m", true);
            } else if prefix.len() > 1 {
                let _ = nvim::api(lua)?.feedkeys(&seq, "n", true);
            } else if raw_prefix == "<leader>" {
                return Toast::info(lua, "No <leader> keymaps registered");
            } else {
                let _ = nvim::api(lua)?.feedkeys(raw_prefix, "n", true);
            }
            return Ok(());
        }

        let popup = open_hint_popup(lua, &prefix, &hints)?;
        let _ = nvim::api(lua)?.cmd("redraw");
        let raw_key = nvim::api(lua)?.getcharstr();
        let _ = popup.close(lua);

        let Ok(key_str) = raw_key else {
            return Ok(());
        };
        let bytes = key_str.as_bytes();
        // Esc or Ctrl-C cancels.
        if bytes.is_empty() || bytes == [0x1b] || bytes == [0x03] {
            return Ok(());
        }
        let Ok(ch) = key_str.to_str() else {
            return Ok(());
        };
        let tok = nvim::api(lua)?
            .normalize_lhs(&ch)
            .unwrap_or_else(|_| ch.to_string());
        prefix.push(tok);

        let next_hints = collect_hints(&mappings, &prefix);
        if next_hints.is_empty() {
            let seq = prefix.join("");
            let mode = if has_exact_mapping(&mappings, &prefix) {
                "m"
            } else {
                "n"
            };
            let _ = nvim::api(lua)?.feedkeys(&seq, mode, true);
            return Ok(());
        }
    }
}

fn bind_prefix(lua: &Lua, prefix: &str) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let opts = lua.create_table_with_capacity(0, 2)?;
    opts.set("silent", true)?;
    opts.set("desc", format!("Show {prefix} keymap hints"))?;
    let owned = prefix.to_string();
    api.keymap_set(
        "n",
        prefix,
        lua.create_function(move |lua, ()| {
            if WhichKeyPlugin::settings(lua).get(crate::keys::ENABLED) {
                show_for_prefix(lua, &owned)?;
            } else if owned != "<leader>" {
                let _ = nvim::api(lua)?.feedkeys(&owned, "n", true);
            }
            Ok(())
        })?,
        &opts,
    )?;
    Ok(())
}

pub fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<WhichKeyState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    bind_prefix(lua, "<leader>")?;

    let extra = WhichKeyPlugin::settings(lua).get(crate::keys::PREFIXES);
    let mut seen = vec!["<leader>".to_string()];
    for p in extra {
        let trimmed = p.trim();
        if trimmed.is_empty() || seen.iter().any(|s| s == trimmed) {
            continue;
        }
        seen.push(trimmed.to_string());
        bind_prefix(lua, trimmed)?;
    }
    Ok(())
}
