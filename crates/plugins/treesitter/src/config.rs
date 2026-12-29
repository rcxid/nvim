//! Settings schema and strongly-typed keys for the `treesitter` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "treesitter";

/// Strongly-typed setting keys declared by the `treesitter` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const LANGUAGES: SettingKey<Vec<String>> = SettingKey::new("languages");
    pub const FOLD: SettingKey<bool> = SettingKey::new("fold");
    pub const CONTEXT_ENABLED: SettingKey<bool> = SettingKey::new("context_enabled");
    pub const CONTEXT_MAX_LINES: SettingKey<i64> = SettingKey::new("context_max_lines");
    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
    pub const STATUS: SettingKey<Vec<String>> = SettingKey::new("status");
    pub const INSTALL: SettingKey<Vec<String>> = SettingKey::new("install");
}

/// Returns the settings schema declared by the `treesitter` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Treesitter".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description: "Automatically start built-in vim.treesitter on matching filetypes."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::LANGUAGES.key.into(),
                label: "Languages".into(),
                description:
                    "Allowlist of parser languages to auto-enable. Empty enables all installed parsers."
                        .into(),
                kind: SettingKind::StringList,
                default: SettingValue::StringList(Vec::new()),
            },
            SettingItem {
                key: keys::FOLD.key.into(),
                label: "Treesitter folding".into(),
                description: "Use vim.treesitter.foldexpr() for buffer folds when enabled.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::CONTEXT_ENABLED.key.into(),
                label: "Sticky context".into(),
                description: "Pin enclosing scope headers at the top of the window while scrolling."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::CONTEXT_MAX_LINES.key.into(),
                label: "Context max lines".into(),
                description: "Maximum number of sticky context header lines to display.".into(),
                kind: SettingKind::Int {
                    min: Some(1),
                    max: Some(8),
                },
                default: SettingValue::Int(3),
            },
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle treesitter".into(),
                description: "Toggle vim.treesitter highlighting for the current buffer.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>zt".into()]),
            },
            SettingItem {
                key: keys::STATUS.key.into(),
                label: "Treesitter status".into(),
                description: "Show Tree-sitter parser status for the current buffer.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>zs".into()]),
            },
            SettingItem {
                key: keys::INSTALL.key.into(),
                label: "Install parser".into(),
                description: "Install a curated Tree-sitter parser interactively.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>zi".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_treesitter_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "treesitter");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "enabled",
                "languages",
                "fold",
                "context_enabled",
                "context_max_lines",
                "toggle",
                "status",
                "install"
            ]
        );
    }
}
