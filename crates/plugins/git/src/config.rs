//! Settings schema and strongly-typed keys for the `git` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "git";

/// Strongly-typed setting keys declared by the `git` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLE_GUTTER: SettingKey<bool> = SettingKey::new("enable_gutter");
    pub const INLINE_BLAME: SettingKey<bool> = SettingKey::new("inline_blame");
    pub const NEXT_HUNK: SettingKey<Vec<String>> = SettingKey::new("next_hunk");
    pub const PREV_HUNK: SettingKey<Vec<String>> = SettingKey::new("prev_hunk");
    pub const PREVIEW_HUNK: SettingKey<Vec<String>> = SettingKey::new("preview_hunk");
    pub const STAGE_HUNK: SettingKey<Vec<String>> = SettingKey::new("stage_hunk");
    pub const RESET_HUNK: SettingKey<Vec<String>> = SettingKey::new("reset_hunk");
    pub const BLAME_LINE: SettingKey<Vec<String>> = SettingKey::new("blame_line");
    pub const STATUS_POPUP: SettingKey<Vec<String>> = SettingKey::new("status_popup");
    pub const BRANCHES_POPUP: SettingKey<Vec<String>> = SettingKey::new("branches_popup");
    pub const LOG_POPUP: SettingKey<Vec<String>> = SettingKey::new("log_popup");
    pub const DIFFVIEW: SettingKey<Vec<String>> = SettingKey::new("diffview");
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
                key: keys::INLINE_BLAME.key.into(),
                label: "Inline blame".into(),
                description: "Show current line git blame virtual text on CursorHold.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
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
            SettingItem {
                key: keys::PREVIEW_HUNK.key.into(),
                label: "Preview hunk".into(),
                description: "Preview the diff of the hunk under the cursor in a floating window."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>gp".into()]),
            },
            SettingItem {
                key: keys::STAGE_HUNK.key.into(),
                label: "Stage hunk".into(),
                description: "Stage the hunk under the cursor into the Git index.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>gs".into()]),
            },
            SettingItem {
                key: keys::RESET_HUNK.key.into(),
                label: "Reset hunk".into(),
                description: "Reset the hunk under the cursor in the buffer (undoable with u)."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>gr".into()]),
            },
            SettingItem {
                key: keys::BLAME_LINE.key.into(),
                label: "Blame line".into(),
                description: "Show git blame details for the current line in a floating window."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>gb".into()]),
            },
            SettingItem {
                key: keys::STATUS_POPUP.key.into(),
                label: "Git status".into(),
                description: "Open the interactive Git status popup.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>gS".into()]),
            },
            SettingItem {
                key: keys::BRANCHES_POPUP.key.into(),
                label: "Git branches".into(),
                description: "Open the interactive Git branch switcher popup.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>gB".into()]),
            },
            SettingItem {
                key: keys::LOG_POPUP.key.into(),
                label: "Git log".into(),
                description: "Open the interactive Git commit log popup.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>gL".into()]),
            },
            SettingItem {
                key: keys::DIFFVIEW.key.into(),
                label: "Diffview".into(),
                description: "Toggle independent tabpage side-by-side Git diffview.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>gd".into()]),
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
        assert_eq!(
            keys,
            vec![
                "enable_gutter",
                "inline_blame",
                "next_hunk",
                "prev_hunk",
                "preview_hunk",
                "stage_hunk",
                "reset_hunk",
                "blame_line",
                "status_popup",
                "branches_popup",
                "log_popup",
                "diffview",
            ]
        );
    }
}
