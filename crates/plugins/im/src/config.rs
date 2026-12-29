//! Settings schema and strongly-typed keys for the `im` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "im";

/// Strongly-typed setting keys declared by the `im` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const DEFAULT_IM: SettingKey<String> = SettingKey::new("default_im");
    pub const RESTORE_ON_INSERT: SettingKey<bool> = SettingKey::new("restore_on_insert");
    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
    pub const SWITCH_DEFAULT: SettingKey<Vec<String>> = SettingKey::new("switch_default");
    pub const CURRENT: SettingKey<Vec<String>> = SettingKey::new("current");
}

/// Returns the settings schema declared by the `im` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Input Method".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description:
                    "Automatically switch to the English input source on InsertLeave/CmdlineLeave."
                        .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::DEFAULT_IM.key.into(),
                label: "Default input source".into(),
                description:
                    "Input source ID to switch to (leave empty to auto-detect macOS ASCII layout)."
                        .into(),
                kind: SettingKind::String,
                default: SettingValue::String(String::new()),
            },
            SettingItem {
                key: keys::RESTORE_ON_INSERT.key.into(),
                label: "Restore on InsertEnter".into(),
                description: "Restore the previous input source when re-entering Insert mode."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle auto switch".into(),
                description: "Toggle automatic English input source switching.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>it".into()]),
            },
            SettingItem {
                key: keys::SWITCH_DEFAULT.key.into(),
                label: "Switch to default IM".into(),
                description: "Switch immediately to the default English input source.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>is".into()]),
            },
            SettingItem {
                key: keys::CURRENT.key.into(),
                label: "Show current IM".into(),
                description: "Show current and detected default input source IDs.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ic".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_im_settings_disabled_by_default() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "im");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "enabled",
                "default_im",
                "restore_on_insert",
                "toggle",
                "switch_default",
                "current",
            ]
        );
        assert_eq!(spec.settings[0].default, SettingValue::Bool(false));
        assert_eq!(spec.settings[2].default, SettingValue::Bool(false));
    }
}
