//! Settings schema and strongly-typed keys for the `autopairs` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "autopairs";

/// Strongly-typed setting keys declared by the `autopairs` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const SKIP_NEXT: SettingKey<bool> = SettingKey::new("skip_next");
    pub const DELETE_PAIR: SettingKey<bool> = SettingKey::new("delete_pair");
    pub const EXPAND_CR: SettingKey<bool> = SettingKey::new("expand_cr");
    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
}

/// Returns the settings schema declared by the `autopairs` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Autopairs".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description: "Automatically pair brackets and quotes while typing.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::SKIP_NEXT.key.into(),
                label: "Skip closing char".into(),
                description:
                    "Step over an existing closing bracket or quote instead of duplicating it."
                        .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::DELETE_PAIR.key.into(),
                label: "Delete pair on BS".into(),
                description: "Delete both characters when pressing <BS> inside an empty pair."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::EXPAND_CR.key.into(),
                label: "Expand Enter".into(),
                description: "Expand empty bracket pairs into indented lines on <CR>.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle autopairs".into(),
                description: "Toggle automatic bracket and quote pairing.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ua".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_autopairs_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "autopairs");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["enabled", "skip_next", "delete_pair", "expand_cr", "toggle"]
        );
    }
}
