//! Settings schema and strongly-typed keys for the `rust` (`rust-analyzer`) plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "rust";

/// Strongly-typed setting keys declared by the `rust` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const EXPAND_MACRO: SettingKey<Vec<String>> = SettingKey::new("expand_macro");
    pub const OPEN_CARGO: SettingKey<Vec<String>> = SettingKey::new("open_cargo");
    pub const PARENT_MODULE: SettingKey<Vec<String>> = SettingKey::new("parent_module");
    pub const RELOAD_WORKSPACE: SettingKey<Vec<String>> = SettingKey::new("reload_workspace");
    pub const RUNNABLES: SettingKey<Vec<String>> = SettingKey::new("runnables");
}

/// Returns the settings schema declared by the `rust` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Rust".into(),
        settings: vec![
            SettingItem {
                key: keys::EXPAND_MACRO.key.into(),
                label: "Expand macro".into(),
                description: "Recursively expand the Rust macro under the cursor.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>rm".into()]),
            },
            SettingItem {
                key: keys::OPEN_CARGO.key.into(),
                label: "Open Cargo.toml".into(),
                description: "Open the Cargo.toml belonging to the current Rust file.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ro".into()]),
            },
            SettingItem {
                key: keys::PARENT_MODULE.key.into(),
                label: "Parent module".into(),
                description: "Jump to the parent module declaration of the current Rust file."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>rp".into()]),
            },
            SettingItem {
                key: keys::RELOAD_WORKSPACE.key.into(),
                label: "Reload workspace".into(),
                description: "Ask rust-analyzer to reload the Cargo workspace.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>rw".into()]),
            },
            SettingItem {
                key: keys::RUNNABLES.key.into(),
                label: "Runnables".into(),
                description: "Pick and run a rust-analyzer runnable target (test/run/bin).".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>rt".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_rust_keymaps() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "rust");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "expand_macro",
                "open_cargo",
                "parent_module",
                "reload_workspace",
                "runnables",
            ]
        );
    }
}
