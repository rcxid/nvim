//! Settings schema and strongly-typed keys for the `dock` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "dock";

/// Strongly-typed setting keys declared by the `dock` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const LEFT_ITEMS: SettingKey<Vec<String>> = SettingKey::new("left_items");
    pub const INFO_LEFT_ITEMS: SettingKey<Vec<String>> = SettingKey::new("info_left_items");
    pub const INFO_RIGHT_ITEMS: SettingKey<Vec<String>> = SettingKey::new("info_right_items");
    pub const RIGHT_ITEMS: SettingKey<Vec<String>> = SettingKey::new("right_items");
    pub const NERD_FONT: SettingKey<bool> = SettingKey::new("nerd_font");
    pub const SEPARATOR: SettingKey<String> = SettingKey::new("separator");
}

fn str_list(items: &[&str]) -> SettingValue {
    SettingValue::StringList(items.iter().map(|s| (*s).to_string()).collect())
}

/// Returns the settings schema declared by the `dock` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Dock".into(),
        settings: vec![
            SettingItem {
                key: keys::LEFT_ITEMS.key.into(),
                label: "Left action items".into(),
                description:
                    "Action buttons displayed in the left dock zone (tree, finder, scratch, settings, terminal)."
                        .into(),
                kind: SettingKind::StringList,
                default: str_list(&["tree"]),
            },
            SettingItem {
                key: keys::INFO_LEFT_ITEMS.key.into(),
                label: "Info left items".into(),
                description:
                    "Info items on the left side of the center zone (branch, file, diagnostics)."
                        .into(),
                kind: SettingKind::StringList,
                default: str_list(&["branch", "file", "diagnostics"]),
            },
            SettingItem {
                key: keys::INFO_RIGHT_ITEMS.key.into(),
                label: "Info right items".into(),
                description:
                    "Info items on the right side of the center zone (mode, cursor, filetype, memory)."
                        .into(),
                kind: SettingKind::StringList,
                default: str_list(&["mode", "cursor", "filetype", "memory"]),
            },
            SettingItem {
                key: keys::RIGHT_ITEMS.key.into(),
                label: "Right action items".into(),
                description:
                    "Action buttons displayed in the right dock zone (tree, finder, scratch, settings, terminal)."
                        .into(),
                kind: SettingKind::StringList,
                default: str_list(&["terminal"]),
            },
            SettingItem {
                key: keys::NERD_FONT.key.into(),
                label: "Use Nerd Font icons".into(),
                description: "Render Nerd Font icons for action items; falls back to text if off."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::SEPARATOR.key.into(),
                label: "Separator".into(),
                description: "Separator string between info items.".into(),
                kind: SettingKind::String,
                default: SettingValue::String(" ".into()),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_dock_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "dock");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "left_items",
                "info_left_items",
                "info_right_items",
                "right_items",
                "nerd_font",
                "separator",
            ]
        );
    }
}
