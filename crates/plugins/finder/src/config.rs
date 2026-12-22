//! Settings schema and strongly-typed keys for the `finder` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "finder";

/// Strongly-typed setting keys declared by the `finder` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const FILES: SettingKey<Vec<String>> = SettingKey::new("files");
    pub const GREP: SettingKey<Vec<String>> = SettingKey::new("grep");
    pub const MAX_RESULTS: SettingKey<i64> = SettingKey::new("max_results");
    pub const PREVIEW_LINES: SettingKey<i64> = SettingKey::new("preview_lines");
    pub const SHOW_HIDDEN: SettingKey<bool> = SettingKey::new("show_hidden");
    pub const SKIP_BINARY: SettingKey<bool> = SettingKey::new("skip_binary");
}

/// Returns the settings schema declared by the `finder` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Finder".into(),
        settings: vec![
            SettingItem {
                key: keys::FILES.key.into(),
                label: "Find files".into(),
                description: "Open the fuzzy file finder with live preview.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ff".into()]),
            },
            SettingItem {
                key: keys::GREP.key.into(),
                label: "Live grep".into(),
                description: "Search file contents across the project with line preview.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>fg".into()]),
            },
            SettingItem {
                key: keys::MAX_RESULTS.key.into(),
                label: "Max results".into(),
                description: "Maximum number of matched files displayed in the list.".into(),
                kind: SettingKind::Int {
                    min: Some(10),
                    max: Some(500),
                },
                default: SettingValue::Int(100),
            },
            SettingItem {
                key: keys::PREVIEW_LINES.key.into(),
                label: "Preview lines".into(),
                description: "Maximum number of lines loaded in the right-hand preview pane."
                    .into(),
                kind: SettingKind::Int {
                    min: Some(20),
                    max: Some(500),
                },
                default: SettingValue::Int(200),
            },
            SettingItem {
                key: keys::SHOW_HIDDEN.key.into(),
                label: "Show hidden files".into(),
                description: "Include dotfiles in search results (.git, target, node_modules remain ignored).".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::SKIP_BINARY.key.into(),
                label: "Skip binary preview".into(),
                description: "Avoid previewing binary or non-UTF-8 files in the preview pane.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_finder_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "finder");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "files",
                "grep",
                "max_results",
                "preview_lines",
                "show_hidden",
                "skip_binary",
            ]
        );
    }
}
