//! Settings schema and strongly-typed keys for the `tree` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "tree";

/// Strongly-typed setting keys declared by the `tree` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
    pub const REVEAL: SettingKey<Vec<String>> = SettingKey::new("reveal");
    pub const WIDTH: SettingKey<i64> = SettingKey::new("width");
    pub const SHOW_HIDDEN: SettingKey<bool> = SettingKey::new("show_hidden");
    pub const GIT_STATUS: SettingKey<bool> = SettingKey::new("git_status");
    pub const AUTO_OPEN: SettingKey<bool> = SettingKey::new("auto_open");
}

/// Returns the settings schema declared by the `tree` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Tree".into(),
        settings: vec![
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle tree".into(),
                description: "Keymap to toggle the left project file tree sidebar.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>et".into()]),
            },
            SettingItem {
                key: keys::REVEAL.key.into(),
                label: "Reveal file".into(),
                description: "Expand ancestors and focus the current buffer file in the tree."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>er".into()]),
            },
            SettingItem {
                key: keys::WIDTH.key.into(),
                label: "Sidebar width".into(),
                description: "Width of the file tree sidebar in columns.".into(),
                kind: SettingKind::Int {
                    min: Some(18),
                    max: Some(80),
                },
                default: SettingValue::Int(30),
            },
            SettingItem {
                key: keys::SHOW_HIDDEN.key.into(),
                label: "Show hidden files".into(),
                description: "Display dotfiles and hidden directories in the tree.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::GIT_STATUS.key.into(),
                label: "Git status".into(),
                description: "Show Git status indicators and propagate them to parent directories."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::AUTO_OPEN.key.into(),
                label: "Auto open".into(),
                description:
                    "Automatically open the file tree when starting nvim with no file arguments."
                        .into(),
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
    fn plugin_spec_declares_tree_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "tree");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "toggle",
                "reveal",
                "width",
                "show_hidden",
                "git_status",
                "auto_open"
            ]
        );
    }
}
