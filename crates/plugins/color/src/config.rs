//! Settings schema and strongly-typed keys for the `color` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "color";

/// Strongly-typed setting keys declared by the `color` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const MODE: SettingKey<String> = SettingKey::new("mode");
}

/// Returns the settings schema declared by the `color` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Color Preview".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description: "Highlight inline hex color literals (#RGB, #RRGGBB, #RRGGBBAA)."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::MODE.key.into(),
                label: "Preview mode".into(),
                description: "How color previews are rendered in the buffer.".into(),
                kind: SettingKind::Enum {
                    options: vec!["virtual".into(), "background".into(), "foreground".into()],
                },
                default: SettingValue::String("virtual".into()),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_color_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "color");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, vec!["enabled", "mode"]);
    }
}
