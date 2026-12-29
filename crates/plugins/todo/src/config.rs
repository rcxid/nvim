//! Settings schema and strongly-typed keys for the `todo` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "todo";

/// Strongly-typed setting keys declared by the `todo` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const LIST: SettingKey<Vec<String>> = SettingKey::new("list");
    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
    pub const NEXT: SettingKey<Vec<String>> = SettingKey::new("next");
    pub const PREV: SettingKey<Vec<String>> = SettingKey::new("prev");
}

/// Returns the settings schema declared by the `todo` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Todo".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description: "Highlight TODO/FIXME/HACK/NOTE/PERF keywords in buffers.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::LIST.key.into(),
                label: "List TODOs".into(),
                description: "Open a paginated popup listing TODO comments across the project."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>xl".into()]),
            },
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle highlights".into(),
                description: "Toggle inline TODO keyword highlighting.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>xt".into()]),
            },
            SettingItem {
                key: keys::NEXT.key.into(),
                label: "Next TODO".into(),
                description: "Jump to the next TODO comment in the current buffer.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["]t".into()]),
            },
            SettingItem {
                key: keys::PREV.key.into(),
                label: "Prev TODO".into(),
                description: "Jump to the previous TODO comment in the current buffer.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["[t".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_todo_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "todo");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, vec!["enabled", "list", "toggle", "next", "prev"]);
    }
}
