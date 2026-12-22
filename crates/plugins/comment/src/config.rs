//! Settings schema and strongly-typed keys for the `comment` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "comment";

/// Strongly-typed setting keys declared by the `comment` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const TOGGLE_LINE: SettingKey<Vec<String>> = SettingKey::new("toggle_line");
    pub const PAD_SPACE: SettingKey<bool> = SettingKey::new("pad_space");
}

/// Returns the settings schema declared by the `comment` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Comment".into(),
        settings: vec![
            SettingItem {
                key: keys::TOGGLE_LINE.key.into(),
                label: "Toggle line comment".into(),
                description: "Keymaps to toggle line comments in normal, visual, and insert modes."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into(), "x".into(), "i".into()],
                },
                default: SettingValue::StringList(vec!["<C-/>".into(), "<C-_>".into()]),
            },
            SettingItem {
                key: keys::PAD_SPACE.key.into(),
                label: "Pad space".into(),
                description: "Insert a single space between comment delimiter and code.".into(),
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
    fn plugin_spec_declares_comment_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "comment");
        assert!(spec.settings.iter().any(|item| item.key == "toggle_line"));
        assert!(spec.settings.iter().any(|item| item.key == "pad_space"));
    }
}
