//! Settings schema and strongly-typed keys for the `accel_jk` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "accel_jk";

/// Strongly-typed setting keys declared by the `accel_jk` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const CURVE: SettingKey<String> = SettingKey::new("curve");
    pub const RESET_MS: SettingKey<i64> = SettingKey::new("reset_ms");
    pub const MAX_STEP: SettingKey<i64> = SettingKey::new("max_step");
    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
}

/// Returns the settings schema declared by the `accel_jk` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Accel JK".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description: "Accelerate cursor movement while holding j or k.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::CURVE.key.into(),
                label: "Acceleration curve".into(),
                description: "Step ramp-up profile (gentle, smooth, fast).".into(),
                kind: SettingKind::Enum {
                    options: vec!["gentle".into(), "smooth".into(), "fast".into()],
                },
                default: SettingValue::String("smooth".into()),
            },
            SettingItem {
                key: keys::RESET_MS.key.into(),
                label: "Reset interval (ms)".into(),
                description: "Reset speed back to 1 line after this pause between repeats.".into(),
                kind: SettingKind::Int {
                    min: Some(50),
                    max: Some(500),
                },
                default: SettingValue::Int(150),
            },
            SettingItem {
                key: keys::MAX_STEP.key.into(),
                label: "Max step".into(),
                description: "Upper cap on lines moved per repeated press.".into(),
                kind: SettingKind::Int {
                    min: Some(1),
                    max: Some(15),
                },
                default: SettingValue::Int(5),
            },
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle accel j/k".into(),
                description: "Toggle accelerated j/k cursor movement.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>uj".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_accel_jk_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "accel_jk");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["enabled", "curve", "reset_ms", "max_step", "toggle"]
        );
    }
}
