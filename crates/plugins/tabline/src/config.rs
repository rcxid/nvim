//! Settings schema and strongly-typed keys for the `tabline` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "tabline";

/// Strongly-typed setting keys declared by the `tabline` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const SHOW_CLOSE_ON_HOVER: SettingKey<bool> = SettingKey::new("show_close_on_hover");
    pub const PAD_WIDTH: SettingKey<i64> = SettingKey::new("pad_width");
    pub const SEPARATOR: SettingKey<String> = SettingKey::new("separator");
    pub const SHOW_MODIFIED_DOT: SettingKey<bool> = SettingKey::new("show_modified_dot");
    pub const TREE_TITLE: SettingKey<String> = SettingKey::new("tree_title");
}

/// Returns the settings schema declared by the `tabline` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Tabline".into(),
        settings: vec![
            SettingItem {
                key: keys::SHOW_CLOSE_ON_HOVER.key.into(),
                label: "Show close button on hover".into(),
                description: "Display a clickable close icon when hovering over a tab.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::PAD_WIDTH.key.into(),
                label: "Tab side padding".into(),
                description:
                    "Symmetric padding columns on both sides of the filename (min 3 for hover icon)."
                        .into(),
                kind: SettingKind::Int {
                    min: Some(1),
                    max: Some(8),
                },
                default: SettingValue::Int(3),
            },
            SettingItem {
                key: keys::SEPARATOR.key.into(),
                label: "Tab separator".into(),
                description: "Optional separator string between adjacent tabs (e.g. │).".into(),
                kind: SettingKind::String,
                default: SettingValue::String(String::new()),
            },
            SettingItem {
                key: keys::SHOW_MODIFIED_DOT.key.into(),
                label: "Show modified dot".into(),
                description: "Show a dot indicator in the right slot for unsaved buffers.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::TREE_TITLE.key.into(),
                label: "Tree sidebar title".into(),
                description: "Header label rendered above the open file tree sidebar.".into(),
                kind: SettingKind::String,
                default: SettingValue::String(" Explorer".into()),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_tabline_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "tabline");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "show_close_on_hover",
                "pad_width",
                "separator",
                "show_modified_dot",
                "tree_title",
            ]
        );
    }
}
