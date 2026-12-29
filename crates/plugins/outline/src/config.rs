//! Settings schema and strongly-typed keys for the `outline` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "outline";

/// Strongly-typed setting keys declared by the `outline` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
    pub const WIDTH: SettingKey<i64> = SettingKey::new("width");
}

/// Returns the settings schema declared by the `outline` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Outline".into(),
        settings: vec![
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle outline".into(),
                description: "Keymap to toggle the LSP code symbol outline sidebar.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>lo".into()]),
            },
            SettingItem {
                key: keys::WIDTH.key.into(),
                label: "Sidebar width".into(),
                description: "Width of the symbol outline sidebar in columns.".into(),
                kind: SettingKind::Int {
                    min: Some(18),
                    max: Some(80),
                },
                default: SettingValue::Int(32),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_outline_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "outline");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, vec!["toggle", "width"]);
    }
}
