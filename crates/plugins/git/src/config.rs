//! Settings schema and strongly-typed keys for the `git` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "git";

/// Strongly-typed setting keys declared by the `git` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLE_GUTTER: SettingKey<bool> = SettingKey::new("enable_gutter");
    pub const NEXT_HUNK: SettingKey<Vec<String>> = SettingKey::new("next_hunk");
    pub const PREV_HUNK: SettingKey<Vec<String>> = SettingKey::new("prev_hunk");
}

/// Returns the settings schema declared by the `git` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Git".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLE_GUTTER.key.into(),
                label: "Enable gutter".into(),
                description: "Show git add/change/delete indicators in the signcolumn.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::NEXT_HUNK.key.into(),
                label: "Next hunk".into(),
                description: "Jump to the next git hunk in the current buffer.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["]c".into()]),
            },
            SettingItem {
                key: keys::PREV_HUNK.key.into(),
                label: "Prev hunk".into(),
                description: "Jump to the previous git hunk in the current buffer.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["[c".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_git_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "git");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, vec!["enable_gutter", "next_hunk", "prev_hunk"]);
    }
}
