//! Settings schema and strongly-typed keys for the `session` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "session";

/// Strongly-typed setting keys declared by the `session` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const AUTO_SAVE: SettingKey<bool> = SettingKey::new("auto_save");
    pub const AUTO_RESTORE: SettingKey<bool> = SettingKey::new("auto_restore");
    pub const MIN_BUFFERS: SettingKey<i64> = SettingKey::new("min_buffers");
}

/// Returns the settings schema declared by the `session` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Session".into(),
        settings: vec![
            SettingItem {
                key: keys::AUTO_SAVE.key.into(),
                label: "Auto save".into(),
                description: "Automatically save the current session on VimLeavePre.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::AUTO_RESTORE.key.into(),
                label: "Auto restore".into(),
                description: "Automatically restore the saved session when starting nvim with no file arguments.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::MIN_BUFFERS.key.into(),
                label: "Min buffers".into(),
                description: "Minimum number of real file buffers required before saving a session.".into(),
                kind: SettingKind::Int {
                    min: Some(1),
                    max: None,
                },
                default: SettingValue::Int(1),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_session_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "session");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, vec!["auto_save", "auto_restore", "min_buffers"]);
    }
}
