//! Settings schema and strongly-typed keys for the `indent_line` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "indent_line";

/// Strongly-typed setting keys declared by the `indent_line` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const CHAR: SettingKey<String> = SettingKey::new("char");
    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
}

/// Returns the settings schema declared by the `indent_line` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Indent Line".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description: "Render subtle vertical indentation guides.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::CHAR.key.into(),
                label: "Guide character".into(),
                description: "Character drawn for each indentation guide (e.g. ▏ or │).".into(),
                kind: SettingKind::String,
                default: SettingValue::String("▏".into()),
            },
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle indent line".into(),
                description: "Toggle vertical indentation guides.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ui".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_indent_line_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "indent_line");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, vec!["enabled", "char", "toggle"]);
    }
}
