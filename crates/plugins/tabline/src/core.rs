//! Pure Rust tabline layout, range calculation, and escaping logic (zero `mlua`).

/// A single buffer tab ready to render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabItem {
    pub buf: i64,
    pub name: String,
    pub display_width: i64,
    pub is_current: bool,
    pub is_modified: bool,
    pub is_hovered: bool,
}

/// 1-based inclusive screen column range occupied by a rendered tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabRange {
    pub buf: i64,
    pub start_col: i64,
    pub end_col: i64,
}

/// Rendering configuration read from `tabline` plugin settings.
#[derive(Debug, Clone)]
pub struct TablineConfig {
    pub show_close_on_hover: bool,
    pub pad_width: i64,
    pub separator: String,
    pub separator_width: i64,
    pub show_modified_dot: bool,
}

/// Output produced by [`compose_tabline`] (named struct instead of a tuple).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedTabline {
    pub text: String,
    pub ranges: Vec<TabRange>,
}

/// Escape literal `%` characters so Neovim does not treat them as tabline directives.
pub fn escape_statusline(text: &str) -> String {
    text.replace('%', "%%")
}

/// Find the buffer whose rendered tab covers `screencol`.
pub fn find_hovered_buf(ranges: &[TabRange], screencol: i64) -> Option<i64> {
    ranges
        .iter()
        .find(|r| screencol >= r.start_col && screencol <= r.end_col)
        .map(|r| r.buf)
}

fn right_slot_text(item: &TabItem, cfg: &TablineConfig, pad: usize) -> String {
    if cfg.show_close_on_hover && item.is_hovered && pad >= 3 {
        let mut s = String::with_capacity(pad + 2);
        s.push(' ');
        s.push('×');
        s.push_str(&" ".repeat(pad - 2));
        return s;
    }
    if cfg.show_modified_dot && item.is_modified && pad >= 3 {
        let mut s = String::with_capacity(pad + 2);
        s.push(' ');
        s.push('●');
        s.push_str(&" ".repeat(pad - 2));
        return s;
    }
    if cfg.show_close_on_hover && item.is_hovered {
        return "×".repeat(pad.min(1)) + &" ".repeat(pad.saturating_sub(1));
    }
    if cfg.show_modified_dot && item.is_modified {
        return "●".repeat(pad.min(1)) + &" ".repeat(pad.saturating_sub(1));
    }
    " ".repeat(pad)
}

/// Compose the Neovim `tabline` string and exact hover column ranges.
pub fn compose_tabline(
    prefix: &str,
    prefix_width: i64,
    items: &[TabItem],
    cfg: &TablineConfig,
) -> ComposedTabline {
    if items.is_empty() {
        return ComposedTabline {
            text: format!("{prefix}%#TabLineFill#"),
            ranges: Vec::new(),
        };
    }

    let pad_i64 = cfg.pad_width.clamp(1, 8);
    // safe: clamped to `1..=8`.
    let pad = pad_i64 as usize;
    let left_pad = " ".repeat(pad);
    let sep = if cfg.separator.is_empty() {
        String::new()
    } else {
        format!("%#NvimCoreTabLineSep#{}", escape_statusline(&cfg.separator))
    };

    let mut parts = Vec::with_capacity(items.len());
    let mut ranges = Vec::with_capacity(items.len());
    let mut col = prefix_width + 1;

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 && cfg.separator_width > 0 {
            col += cfg.separator_width;
        }
        let hl = if item.is_current {
            "%#TabLineSel#"
        } else {
            "%#TabLine#"
        };
        let label = format!("{left_pad}{}", escape_statusline(&item.name));
        let right_slot = right_slot_text(item, cfg, pad);
        let total_w = pad_i64 + item.display_width + pad_i64;
        ranges.push(TabRange {
            buf: item.buf,
            start_col: col,
            end_col: col + total_w - 1,
        });
        col += total_w;

        let open_part = format!(
            "{hl}%{}@v:lua.require'nvim_core'.tabline.click@{label}%T",
            item.buf
        );
        let close_part = format!(
            "{hl}%{}@v:lua.require'nvim_core'.tabline.close@{right_slot}%T",
            item.buf
        );
        parts.push(format!("{open_part}{close_part}"));
    }

    // Keep the left sidebar offset pinned even when tabs overflow horizontally.
    let truncate_mark = if prefix.is_empty() { "" } else { "%<" };
    ComposedTabline {
        text: format!("{prefix}{truncate_mark}{}%#TabLineFill#", parts.join(&sep)),
        ranges,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_cfg() -> TablineConfig {
        TablineConfig {
            show_close_on_hover: true,
            pad_width: 3,
            separator: String::new(),
            separator_width: 0,
            show_modified_dot: true,
        }
    }

    #[test]
    fn hover_keeps_exact_column_width_and_range() {
        let cfg = default_cfg();
        let base = vec![TabItem {
            buf: 1,
            name: "init.lua".into(),
            display_width: 8,
            is_current: true,
            is_modified: false,
            is_hovered: false,
        }];
        let mut hovered = base.clone();
        hovered[0].is_hovered = true;

        let r1 = compose_tabline("", 0, &base, &cfg);
        let r2 = compose_tabline("", 0, &hovered, &cfg);
        assert_eq!(r1.ranges, r2.ranges);
        assert_eq!(r1.ranges[0].start_col, 1);
        assert_eq!(r1.ranges[0].end_col, 14);
        assert!(!r1.text.contains('×'));
        assert!(r2.text.contains(" × "));
    }

    #[test]
    fn separator_offsets_hover_ranges_accurately() {
        let cfg = TablineConfig {
            separator: "│".into(),
            separator_width: 1,
            ..default_cfg()
        };
        let items = vec![
            TabItem {
                buf: 1,
                name: "a.rs".into(),
                display_width: 4,
                is_current: true,
                is_modified: false,
                is_hovered: false,
            },
            TabItem {
                buf: 2,
                name: "b.rs".into(),
                display_width: 4,
                is_current: false,
                is_modified: true,
                is_hovered: false,
            },
        ];
        let out = compose_tabline("PREFIX│", 7, &items, &cfg);
        assert_eq!(out.ranges[0].start_col, 8);
        assert_eq!(out.ranges[0].end_col, 17);
        assert_eq!(out.ranges[1].start_col, 19);
        assert_eq!(out.ranges[1].end_col, 28);
        assert!(out.text.contains(" ● "));
        assert_eq!(find_hovered_buf(&out.ranges, 10), Some(1));
        assert_eq!(find_hovered_buf(&out.ranges, 18), None);
        assert_eq!(find_hovered_buf(&out.ranges, 20), Some(2));
    }

    #[test]
    fn escapes_percent_in_tab_name() {
        assert_eq!(escape_statusline("100%.lua"), "100%%.lua");
    }
}
