//! Settings schema and strongly-typed keys for the `crates` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "crates";

/// Strongly-typed setting keys declared by the `crates` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const ENABLED: SettingKey<bool> = SettingKey::new("enabled");
    pub const OFFLINE: SettingKey<bool> = SettingKey::new("offline");
    pub const SHOW_PRERELEASE: SettingKey<bool> = SettingKey::new("show_prerelease");
    pub const CACHE_TTL_MINS: SettingKey<i64> = SettingKey::new("cache_ttl_mins");
    pub const WORKSPACE_HINTS: SettingKey<bool> = SettingKey::new("workspace_hints");
    pub const COOLDOWN_HIDE_IN_HINTS: SettingKey<bool> = SettingKey::new("cooldown_hide_in_hints");
    pub const COOLDOWN_HIDE_IN_COMPLETION: SettingKey<bool> =
        SettingKey::new("cooldown_hide_in_completion");
    pub const REFRESH: SettingKey<Vec<String>> = SettingKey::new("refresh");
    pub const UPGRADE: SettingKey<Vec<String>> = SettingKey::new("upgrade");
    pub const UPGRADE_ALL: SettingKey<Vec<String>> = SettingKey::new("upgrade_all");
    pub const SORT: SettingKey<Vec<String>> = SettingKey::new("sort");
}

/// Returns the settings schema declared by the `crates` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Crates".into(),
        settings: vec![
            SettingItem {
                key: keys::ENABLED.key.into(),
                label: "Enabled".into(),
                description: "Show dependency version hints inside Cargo.toml files.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::OFFLINE.key.into(),
                label: "Offline mode".into(),
                description: "Read only local Cargo index and disk cache (network refresh in M3)."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::SHOW_PRERELEASE.key.into(),
                label: "Show pre-releases".into(),
                description: "Include alpha/beta/rc versions in upgrade hints and completions."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::CACHE_TTL_MINS.key.into(),
                label: "Cache TTL (mins)".into(),
                description: "Disk cache lifetime in minutes for fetched index metadata (M3)."
                    .into(),
                kind: SettingKind::Int {
                    min: Some(5),
                    max: Some(10080),
                },
                default: SettingValue::Int(120),
            },
            SettingItem {
                key: keys::WORKSPACE_HINTS.key.into(),
                label: "Workspace hints".into(),
                description: "Display inherited versions inline on `workspace = true` entries."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::COOLDOWN_HIDE_IN_HINTS.key.into(),
                label: "Hide cooldown in hints".into(),
                description:
                    "Skip versions newer than `[registry] global-min-publish-age` in upgrade hints and upgrades."
                        .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::COOLDOWN_HIDE_IN_COMPLETION.key.into(),
                label: "Hide cooldown in completion".into(),
                description:
                    "Skip versions newer than `[registry] global-min-publish-age` in version completion."
                        .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::REFRESH.key.into(),
                label: "Refresh crates".into(),
                description: "Refresh Cargo index hints for open Cargo.toml buffers.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>rr".into()]),
            },
            SettingItem {
                key: keys::UPGRADE.key.into(),
                label: "Upgrade crate".into(),
                description: "Upgrade the dependency under the cursor.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ru".into()]),
            },
            SettingItem {
                key: keys::UPGRADE_ALL.key.into(),
                label: "Upgrade all crates".into(),
                description: "Upgrade all compatible dependencies in the current Cargo.toml.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ra".into()]),
            },
            SettingItem {
                key: keys::SORT.key.into(),
                label: "Sort dependencies".into(),
                description: "Alphabetically sort dependency sections in Cargo.toml.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>rs".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_crates_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "crates");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "enabled",
                "offline",
                "show_prerelease",
                "cache_ttl_mins",
                "workspace_hints",
                "cooldown_hide_in_hints",
                "cooldown_hide_in_completion",
                "refresh",
                "upgrade",
                "upgrade_all",
                "sort",
            ]
        );
    }
}
