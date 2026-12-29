//! Settings schema and strongly-typed keys for the `terminal` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "terminal";

/// Strongly-typed setting keys declared by the `terminal` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const SHELL: SettingKey<String> = SettingKey::new("shell");
    pub const MODE: SettingKey<String> = SettingKey::new("mode");
    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
    pub const TOGGLE_FLOAT: SettingKey<Vec<String>> = SettingKey::new("toggle_float");
    pub const TOGGLE_BOTTOM: SettingKey<Vec<String>> = SettingKey::new("toggle_bottom");
    pub const LIST: SettingKey<Vec<String>> = SettingKey::new("list");
    pub const NEW: SettingKey<Vec<String>> = SettingKey::new("new");
    pub const PREV: SettingKey<Vec<String>> = SettingKey::new("prev");
    pub const CLOSE: SettingKey<Vec<String>> = SettingKey::new("close");
    pub const FLOAT_WIDTH: SettingKey<i64> = SettingKey::new("float_width");
    pub const FLOAT_HEIGHT: SettingKey<i64> = SettingKey::new("float_height");
    pub const BOTTOM_HEIGHT: SettingKey<i64> = SettingKey::new("bottom_height");
    pub const START_INSERT: SettingKey<bool> = SettingKey::new("start_insert");
}

/// Returns the settings schema declared by the `terminal` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Terminal".into(),
        settings: vec![
            SettingItem {
                key: keys::SHELL.key.into(),
                label: "Shell".into(),
                description:
                    "Custom shell executable (e.g. /bin/zsh, fish, pwsh). Empty uses system default."
                        .into(),
                kind: SettingKind::String,
                default: SettingValue::String(String::new()),
            },
            SettingItem {
                key: keys::MODE.key.into(),
                label: "Default mode".into(),
                description: "Default display mode when toggling the terminal.".into(),
                kind: SettingKind::Enum {
                    options: vec!["float".into(), "bottom".into()],
                },
                default: SettingValue::String("float".into()),
            },
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle terminal".into(),
                description: "Toggle show/hide using the default mode (n/i/t).".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into(), "i".into(), "t".into()],
                },
                default: SettingValue::StringList(vec!["<C-\\>".into()]),
            },
            SettingItem {
                key: keys::TOGGLE_FLOAT.key.into(),
                label: "Toggle float terminal".into(),
                description: "Toggle show/hide in floating window mode.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>tf".into()]),
            },
            SettingItem {
                key: keys::TOGGLE_BOTTOM.key.into(),
                label: "Toggle bottom terminal".into(),
                description: "Toggle show/hide below the editor area.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>tb".into()]),
            },
            SettingItem {
                key: keys::LIST.key.into(),
                label: "List terminals".into(),
                description: "List and manage terminal instances.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>tl".into()]),
            },
            SettingItem {
                key: keys::NEW.key.into(),
                label: "New terminal".into(),
                description: "Create a new terminal instance.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>tn".into()]),
            },
            SettingItem {
                key: keys::PREV.key.into(),
                label: "Prev terminal".into(),
                description: "Switch to the previous terminal instance.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>tp".into()]),
            },
            SettingItem {
                key: keys::CLOSE.key.into(),
                label: "Close terminal".into(),
                description: "Close the active terminal instance (with confirmation).".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>tc".into()]),
            },
            SettingItem {
                key: keys::FLOAT_WIDTH.key.into(),
                label: "Float width (%)".into(),
                description: "Width percentage of the floating terminal window.".into(),
                kind: SettingKind::Int {
                    min: Some(40),
                    max: Some(100),
                },
                default: SettingValue::Int(80),
            },
            SettingItem {
                key: keys::FLOAT_HEIGHT.key.into(),
                label: "Float height (%)".into(),
                description: "Height percentage of the floating terminal window.".into(),
                kind: SettingKind::Int {
                    min: Some(30),
                    max: Some(95),
                },
                default: SettingValue::Int(75),
            },
            SettingItem {
                key: keys::BOTTOM_HEIGHT.key.into(),
                label: "Bottom height (rows)".into(),
                description: "Height in rows of the bottom split terminal.".into(),
                kind: SettingKind::Int {
                    min: Some(5),
                    max: Some(40),
                },
                default: SettingValue::Int(14),
            },
            SettingItem {
                key: keys::START_INSERT.key.into(),
                label: "Start in insert mode".into(),
                description: "Enter terminal mode automatically when opening or focusing.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_terminal_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "terminal");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "shell",
                "mode",
                "toggle",
                "toggle_float",
                "toggle_bottom",
                "list",
                "new",
                "prev",
                "close",
                "float_width",
                "float_height",
                "bottom_height",
                "start_insert",
            ]
        );
    }
}
