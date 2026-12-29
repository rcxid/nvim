//! Settings schema and strongly-typed keys for the `which_key` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "which_key";

/// Strongly-typed setting keys declared by the `which_key` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const COLUMNS: SettingKey<i64> = SettingKey::new("columns");
    pub const PREFIXES: SettingKey<Vec<String>> = SettingKey::new("prefixes");
}

/// Returns the settings schema declared by the `which_key` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Which Key".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description: "Show keymap hints popup when pausing after <leader> or prefixes."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::COLUMNS.key.into(),
                label: "Columns".into(),
                description: "Number of hint columns in the popup grid.".into(),
                kind: SettingKind::Int {
                    min: Some(1),
                    max: Some(6),
                },
                default: SettingValue::Int(3),
            },
            SettingItem {
                key: keys::PREFIXES.key.into(),
                label: "Extra prefixes".into(),
                description: "Additional normal-mode prefix keys that trigger keymap hints.".into(),
                kind: SettingKind::StringList,
                default: SettingValue::StringList(vec!["g".into(), "[".into(), "]".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_which_key_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "which_key");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, vec!["enabled", "columns", "prefixes"]);
    }
}
