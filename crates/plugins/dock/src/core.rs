//! Pure Rust formatting, truncation, and layout assembly for `dock` (zero `mlua`).

use nvim_core_types::dock::{DockItemKind, DockItemSpec};

/// Look up a dock item by identifier inside `registry`.
pub fn find_item<'a>(registry: &'a [DockItemSpec], id: &str) -> Option<&'a DockItemSpec> {
    registry.iter().find(|spec| spec.id == id)
}

/// Escape literal `%` characters so Neovim does not interpret them as statusline directives.
pub fn escape_statusline(text: &str) -> String {
    text.replace('%', "%%")
}

/// Mode label and highlight group pair (named struct instead of a tuple).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeStyle {
    pub label: &'static str,
    pub hl: &'static str,
}

/// Map a Neovim mode code to its display label and highlight group.
pub fn mode_style(mode: &str) -> ModeStyle {
    match mode {
        "n" | "niI" | "niR" | "niV" | "nt" => ModeStyle {
            label: "NORMAL",
            hl: "NvimCoreDockModeNormal",
        },
        "no" | "nov" | "noV" | "no\x16" => ModeStyle {
            label: "OP",
            hl: "NvimCoreDockModeCommand",
        },
        "v" => ModeStyle {
            label: "VISUAL",
            hl: "NvimCoreDockModeVisual",
        },
        "V" => ModeStyle {
            label: "V-LINE",
            hl: "NvimCoreDockModeVisual",
        },
        "\x16" => ModeStyle {
            label: "V-BLOCK",
            hl: "NvimCoreDockModeVisual",
        },
        "s" => ModeStyle {
            label: "SELECT",
            hl: "NvimCoreDockModeVisual",
        },
        "S" => ModeStyle {
            label: "S-LINE",
            hl: "NvimCoreDockModeVisual",
        },
        "\x13" => ModeStyle {
            label: "S-BLOCK",
            hl: "NvimCoreDockModeVisual",
        },
        "i" | "ic" | "ix" => ModeStyle {
            label: "INSERT",
            hl: "NvimCoreDockModeInsert",
        },
        "R" | "Rc" | "Rx" | "Rv" => ModeStyle {
            label: "REPLACE",
            hl: "NvimCoreDockModeReplace",
        },
        "c" => ModeStyle {
            label: "COMMAND",
            hl: "NvimCoreDockModeCommand",
        },
        "cv" | "ce" => ModeStyle {
            label: "EX",
            hl: "NvimCoreDockModeCommand",
        },
        "r" => ModeStyle {
            label: "PROMPT",
            hl: "NvimCoreDockModeCommand",
        },
        "rm" => ModeStyle {
            label: "MORE",
            hl: "NvimCoreDockModeCommand",
        },
        "r?" => ModeStyle {
            label: "CONFIRM",
            hl: "NvimCoreDockModeCommand",
        },
        "!" => ModeStyle {
            label: "SHELL",
            hl: "NvimCoreDockModeCommand",
        },
        "t" => ModeStyle {
            label: "NORMAL",
            hl: "NvimCoreDockModeNormal",
        },
        _ => ModeStyle {
            label: "NORMAL",
            hl: "NvimCoreDockModeNormal",
        },
    }
}

/// Shorten intermediate directory segments to a single character (keeping leading `~`/`/` and basename).
pub fn shorten_path(path: &str) -> String {
    let mut parts: Vec<&str> = path.split('/').collect();
    if parts.len() <= 2 {
        return path.to_string();
    }
    let last_idx = parts.len() - 1;
    let mut out = Vec::with_capacity(parts.len());
    for (idx, seg) in parts.drain(..).enumerate() {
        if idx == last_idx || seg.is_empty() || seg == "~" || seg == "." || seg == ".." {
            out.push(seg.to_string());
        } else if let Some(first) = seg.chars().next() {
            if first == '.' {
                let second = seg.chars().nth(1);
                if let Some(ch) = second {
                    let mut s = String::with_capacity(2);
                    s.push('.');
                    s.push(ch);
                    out.push(s);
                } else {
                    out.push(".".to_string());
                }
            } else {
                out.push(first.to_string());
            }
        }
    }
    out.join("/")
}

/// Truncate `text` from the left with a leading `…` so at most `max_chars` characters remain.
pub fn truncate_left(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 1 {
        return "…".to_string();
    }
    let keep = max_chars - 1;
    let start = chars.len() - keep;
    let mut out = String::with_capacity(keep + 3);
    out.push('…');
    for ch in &chars[start..] {
        out.push(*ch);
    }
    out
}

/// Format a file path with optional status suffix (`+`, `RO`) within `max_chars` characters.
pub fn format_file_label(raw_label: &str, suffix: &str, max_chars: usize) -> String {
    let suffix_len = suffix.chars().count();
    let budget = max_chars.saturating_sub(suffix_len);
    let mut label = raw_label.to_string();
    if budget > 0 && label.chars().count() > budget {
        let shortened = shorten_path(&label);
        if shortened.chars().count() <= budget {
            label = shortened;
        } else {
            label = truncate_left(&label, budget.max(8));
        }
    }
    format!("{}{}", escape_statusline(&label), suffix)
}

/// Slot configuration read from `dock` plugin settings.
#[derive(Debug, Clone)]
pub struct DockLayoutConfig {
    pub left_items: Vec<String>,
    pub info_left_items: Vec<String>,
    pub info_right_items: Vec<String>,
    pub right_items: Vec<String>,
    pub nerd_font: bool,
    pub separator: String,
    pub max_file_chars: usize,
}

/// Dynamic editor state collected for a single statusline render pass.
#[derive(Debug, Clone, Default)]
pub struct DockRenderData {
    pub mode: String,
    pub branch: Option<String>,
    pub file_label: String,
    pub file_suffix: String,
    pub errors: i64,
    pub warnings: i64,
    pub filetype: String,
    pub cursor_text: String,
    pub memory_text: String,
    pub active_actions: Vec<String>,
}

const KIB: f64 = 1024.0;
const MIB: f64 = 1024.0 * KIB;
const GIB: f64 = 1024.0 * MIB;

/// Format a byte count (e.g. `lua.used_memory()`) for compact statusline display.
pub fn format_memory(bytes: usize) -> String {
    // safe: display-only formatting of Lua VM memory usage.
    let bytes = bytes as f64;
    if bytes >= GIB {
        format!("{:.2} GiB", bytes / GIB)
    } else if bytes >= MIB {
        format!("{:.2} MiB", bytes / MIB)
    } else if bytes >= KIB {
        format!("{:.2} KiB", bytes / KIB)
    } else {
        format!("{:.0} B", bytes)
    }
}

fn render_action(spec: &DockItemSpec, nerd_font: bool, is_active: bool) -> String {
    let label = if nerd_font { spec.icon } else { spec.text };
    let body = format!(
        "%@v:lua.require'nvim_core'.dock.click_{}@ {label} %X",
        spec.id
    );
    if is_active {
        format!("%#NvimCoreDockActionActive#{body}%#StatusLine#")
    } else {
        body
    }
}

fn render_info_item(spec: &DockItemSpec, data: &DockRenderData, cfg: &DockLayoutConfig) -> String {
    match spec.id {
        "mode" => {
            let style = mode_style(&data.mode);
            format!("%#{}# {} %#StatusLine#", style.hl, style.label)
        }
        "branch" => match &data.branch {
            Some(b) if !b.is_empty() => {
                let prefix = if cfg.nerd_font { " " } else { "" };
                format!("{prefix}{}", escape_statusline(b))
            }
            _ => String::new(),
        },
        "file" => {
            let formatted =
                format_file_label(&data.file_label, &data.file_suffix, cfg.max_file_chars);
            format!("%<{formatted}")
        }
        "diagnostics" => {
            if data.errors == 0 && data.warnings == 0 {
                return String::new();
            }
            let mut parts = Vec::with_capacity(2);
            if data.errors > 0 {
                parts.push(format!("%#DiagnosticError#E:{}", data.errors));
            }
            if data.warnings > 0 {
                parts.push(format!("%#DiagnosticWarn#W:{}", data.warnings));
            }
            format!("{}%#StatusLine#", parts.join(" "))
        }
        "filetype" => {
            if data.filetype.is_empty() {
                String::new()
            } else {
                escape_statusline(&data.filetype)
            }
        }
        "cursor" => escape_statusline(&data.cursor_text),
        "memory" => {
            if data.memory_text.is_empty() {
                String::new()
            } else {
                let prefix = if cfg.nerd_font { "󰍛" } else { spec.text };
                format!("{prefix} {}", escape_statusline(&data.memory_text))
            }
        }
        _ => String::new(),
    }
}

fn render_slot(
    registry: &[DockItemSpec],
    items: &[String],
    data: &DockRenderData,
    cfg: &DockLayoutConfig,
    sep: &str,
) -> String {
    let mut rendered = Vec::new();
    for id in items {
        let Some(spec) = find_item(registry, id.as_str()) else {
            continue;
        };
        let chunk = match spec.kind {
            DockItemKind::Action => {
                let is_active = data.active_actions.iter().any(|id| id == spec.id);
                render_action(spec, cfg.nerd_font, is_active)
            }
            DockItemKind::Info => render_info_item(spec, data, cfg),
        };
        if !chunk.is_empty() {
            rendered.push(chunk);
        }
    }
    rendered.join(sep)
}

/// Assemble the final Neovim statusline string across all 4 configured slots.
pub fn compose_dock(
    registry: &[DockItemSpec],
    data: &DockRenderData,
    cfg: &DockLayoutConfig,
) -> String {
    let left = render_slot(registry, &cfg.left_items, data, cfg, "");
    let info_left = render_slot(registry, &cfg.info_left_items, data, cfg, &cfg.separator);
    let info_right = render_slot(registry, &cfg.info_right_items, data, cfg, &cfg.separator);
    let right = render_slot(registry, &cfg.right_items, data, cfg, "");

    let mut out = String::new();
    if !left.is_empty() {
        out.push_str("%#StatusLine#");
        out.push_str(&left);
        out.push_str("%#NvimCoreDockSeparator#│%#StatusLine#");
    }
    if !info_left.is_empty() {
        out.push(' ');
        out.push_str(&info_left);
    }
    out.push_str("%=");
    if !info_right.is_empty() {
        out.push_str(&info_right);
        out.push(' ');
    }
    if !right.is_empty() {
        out.push_str("%#NvimCoreDockSeparator#│%#StatusLine#");
        out.push_str(&right);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_registry() -> Vec<DockItemSpec> {
        vec![
            DockItemSpec::action("tree", "󰙅", "[Tree]", "tree", "toggle"),
            DockItemSpec::action("terminal", "", "[Term]", "terminal", "toggle"),
            DockItemSpec::info("mode", "", "mode"),
            DockItemSpec::info("branch", "", "branch"),
            DockItemSpec::info("file", "", "file"),
            DockItemSpec::info("diagnostics", "", "diagnostics"),
            DockItemSpec::info("filetype", "", "filetype"),
            DockItemSpec::info("cursor", "", "cursor"),
            DockItemSpec::info("memory", "󰍛", "MEM"),
        ]
    }

    fn default_cfg() -> DockLayoutConfig {
        DockLayoutConfig {
            left_items: vec!["tree".into()],
            info_left_items: vec!["branch".into(), "file".into(), "diagnostics".into()],
            info_right_items: vec![
                "mode".into(),
                "cursor".into(),
                "filetype".into(),
                "memory".into(),
            ],
            right_items: vec!["terminal".into()],
            nerd_font: true,
            separator: " ".into(),
            max_file_chars: 40,
        }
    }

    #[test]
    fn shorten_path_compacts_parent_dirs_and_preserves_filename() {
        let shortened = shorten_path("~/.local/share/nvim/nvim_core/scratch/note.md");
        assert_eq!(shortened, "~/.l/s/n/n/s/note.md");
        assert_eq!(shorten_path("init.lua"), "init.lua");
    }

    #[test]
    fn truncate_left_keeps_tail_with_ellipsis() {
        assert_eq!(truncate_left("abcdef", 4), "…def");
        assert_eq!(truncate_left("abc", 5), "abc");
    }

    #[test]
    fn format_file_label_escapes_percent_and_preserves_suffix() {
        assert_eq!(format_file_label("100%.md", " RO", 20), "100%%.md RO");
    }

    #[test]
    fn compose_dock_renders_all_four_slots_and_ignores_unknown_ids() {
        let mut cfg = default_cfg();
        cfg.info_left_items.push("does_not_exist".into());
        let data = DockRenderData {
            mode: "n".into(),
            branch: Some("main".into()),
            file_label: "src/lib.rs".into(),
            file_suffix: String::new(),
            errors: 1,
            warnings: 0,
            filetype: "rust".into(),
            cursor_text: "10:2 50%".into(),
            memory_text: "1.25 MiB".into(),
            active_actions: vec!["tree".into()],
        };
        let out = compose_dock(&test_registry(), &data, &cfg);
        assert!(out.contains("click_tree"));
        assert!(out.contains("NvimCoreDockActionActive"));
        assert!(out.contains("click_terminal"));
        assert!(out.contains("main"));
        assert!(out.contains("%<src/lib.rs"));
        assert!(out.contains("E:1"));
        assert!(out.contains("NvimCoreDockModeNormal"));
        assert!(out.contains("10:2 50%%"));
        assert!(out.contains("rust"));
        assert!(out.contains("1.25 MiB"));
        assert!(!out.contains("does_not_exist"));
    }

    #[test]
    fn compose_dock_supports_plain_text_fallback_and_empty_slots() {
        let mut cfg = default_cfg();
        cfg.nerd_font = false;
        cfg.left_items = vec!["tree".into()];
        cfg.right_items.clear();
        let data = DockRenderData {
            mode: "i".into(),
            branch: None,
            file_label: "README.md".into(),
            file_suffix: " +".into(),
            errors: 0,
            warnings: 0,
            filetype: String::new(),
            cursor_text: "1:1 100%".into(),
            memory_text: "512.00 KiB".into(),
            active_actions: Vec::new(),
        };
        let out = compose_dock(&test_registry(), &data, &cfg);
        assert!(out.contains("[Tree]"));
        assert!(out.contains("MEM 512.00 KiB"));
        assert!(!out.contains("click_terminal"));
        assert!(out.contains("NvimCoreDockModeInsert"));
    }

    #[test]
    fn format_memory_formats_units() {
        assert_eq!(format_memory(512), "512 B");
        assert_eq!(format_memory(1536), "1.50 KiB");
        assert_eq!(format_memory(2 * 1024 * 1024), "2.00 MiB");
    }

    #[test]
    fn mode_style_maps_common_modes() {
        assert_eq!(mode_style("n").label, "NORMAL");
        assert_eq!(mode_style("i").label, "INSERT");
        assert_eq!(mode_style("v").label, "VISUAL");
        assert_eq!(mode_style("c").label, "COMMAND");
        assert_eq!(mode_style("R").label, "REPLACE");
        assert_eq!(mode_style("t").label, "NORMAL");
    }
}
