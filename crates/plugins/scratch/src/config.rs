//! Settings schema and strongly-typed keys for the `scratch` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "scratch";

/// Strongly-typed setting keys declared by the `scratch` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const NEW: SettingKey<Vec<String>> = SettingKey::new("new");
    pub const LIST: SettingKey<Vec<String>> = SettingKey::new("list");
    pub const DEFAULT_EXT: SettingKey<String> = SettingKey::new("default_ext");
    pub const FILE_TYPES: SettingKey<Vec<String>> = SettingKey::new("file_types");
    pub const PREVIEW_LINES: SettingKey<i64> = SettingKey::new("preview_lines");
}

/// Returns the settings schema declared by the `scratch` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Scratch".into(),
        settings: vec![
            SettingItem {
                key: keys::NEW.key.into(),
                label: "New scratch file".into(),
                description: "Pick a file type (or add a custom one) and create a new scratch file."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>sn".into()]),
            },
            SettingItem {
                key: keys::LIST.key.into(),
                label: "List scratch files".into(),
                description: "Open the dual-pane scratch file list and preview window.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>sl".into()]),
            },
            SettingItem {
                key: keys::DEFAULT_EXT.key.into(),
                label: "Default extension".into(),
                description: "Fallback file extension when creating scratch files.".into(),
                kind: SettingKind::String,
                default: SettingValue::String("md".into()),
            },
            SettingItem {
                key: keys::FILE_TYPES.key.into(),
                label: "File types".into(),
                description:
                    "Selectable file extensions when creating a scratch file. Custom entries are appended automatically."
                        .into(),
                kind: SettingKind::StringList,
                default: SettingValue::StringList(vec![
                    "md".into(),
                    "txt".into(),
                    "lua".into(),
                    "rs".into(),
                    "json".into(),
                    "toml".into(),
                ]),
            },
            SettingItem {
                key: keys::PREVIEW_LINES.key.into(),
                label: "Preview lines".into(),
                description: "Maximum number of lines loaded in the right-hand preview pane."
                    .into(),
                kind: SettingKind::Int {
                    min: Some(20),
                    max: Some(500),
                },
                default: SettingValue::Int(200),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_scratch_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "scratch");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["new", "list", "default_ext", "file_types", "preview_lines"]
        );
    }
}
