//! Settings schema and strongly-typed keys for the `theme` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "theme";

/// Strongly-typed setting keys declared by the `theme` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const NAME: SettingKey<String> = SettingKey::new("name");
    pub const PICK: SettingKey<Vec<String>> = SettingKey::new("pick");
}

/// Returns the settings schema declared by the `theme` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Theme".into(),
        settings: vec![
            SettingItem {
                key: keys::NAME.key.into(),
                label: "Colorscheme".into(),
                description:
                    "Active colorscheme (built-in or custom TOML in data/nvim_core/themes/).".into(),
                kind: SettingKind::Enum {
                    options: vec![
                        "killer_queen".into(),
                        "nvim_core".into(),
                        "jetbrains_dark".into(),
                    ],
                },
                default: SettingValue::String("killer_queen".into()),
            },
            SettingItem {
                key: keys::PICK.key.into(),
                label: "Switch theme".into(),
                description: "Open colorscheme picker.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ut".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_theme_name_enum() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "theme");
        assert_eq!(spec.settings.len(), 2);
        assert_eq!(spec.settings[0].key, "name");
        assert_eq!(spec.settings[1].key, "pick");
    }
}
