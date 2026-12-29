//! Settings schema and strongly-typed keys for the `agent` plugin.

use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "agent";

/// Strongly-typed setting keys declared by the `agent` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const BACKEND: SettingKey<String> = SettingKey::new("backend");
    pub const CLI_PRESET: SettingKey<String> = SettingKey::new("cli_preset");
    pub const CLI_CMD: SettingKey<String> = SettingKey::new("cli_cmd");
    pub const BASE_URL: SettingKey<String> = SettingKey::new("base_url");
    pub const MODEL: SettingKey<String> = SettingKey::new("model");
    pub const API_KEY_ENV: SettingKey<String> = SettingKey::new("api_key_env");
    pub const MAX_STEPS: SettingKey<i64> = SettingKey::new("max_steps");
    pub const AUTO_APPROVE_READ: SettingKey<bool> = SettingKey::new("auto_approve_read");
    pub const PANEL_WIDTH: SettingKey<i64> = SettingKey::new("panel_width");
    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
    pub const ASK: SettingKey<Vec<String>> = SettingKey::new("ask");
    pub const PRESET: SettingKey<Vec<String>> = SettingKey::new("preset");
    pub const CLEAR: SettingKey<Vec<String>> = SettingKey::new("clear");
    pub const STOP: SettingKey<Vec<String>> = SettingKey::new("stop");
}

/// Returns the settings schema declared by the `agent` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Agent".into(),
        settings: vec![
            SettingItem {
                key: keys::BACKEND.key.into(),
                label: "Backend".into(),
                description: "Agent backend: `cli` (official CLI bridge) or `http` (OpenAI-compatible API, M3)."
                    .into(),
                kind: SettingKind::Enum {
                    options: vec!["cli".into(), "http".into()],
                },
                default: SettingValue::String("cli".into()),
            },
            SettingItem {
                key: keys::CLI_PRESET.key.into(),
                label: "CLI preset".into(),
                description: "Built-in CLI preset (`codex`, `gemini`, or `custom` using cli_cmd)."
                    .into(),
                kind: SettingKind::Enum {
                    options: vec!["codex".into(), "gemini".into(), "custom".into()],
                },
                default: SettingValue::String("codex".into()),
            },
            SettingItem {
                key: keys::CLI_CMD.key.into(),
                label: "CLI command".into(),
                description:
                    "Custom command invoked when `cli_preset` is `custom` (reads prompt from stdin)."
                        .into(),
                kind: SettingKind::String,
                default: SettingValue::String("codex exec -".into()),
            },
            SettingItem {
                key: keys::BASE_URL.key.into(),
                label: "Base URL".into(),
                description: "OpenAI-compatible API base URL for HttpBackend (M3).".into(),
                kind: SettingKind::String,
                default: SettingValue::String(String::new()),
            },
            SettingItem {
                key: keys::MODEL.key.into(),
                label: "Model".into(),
                description: "Model identifier for HttpBackend (M3).".into(),
                kind: SettingKind::String,
                default: SettingValue::String(String::new()),
            },
            SettingItem {
                key: keys::API_KEY_ENV.key.into(),
                label: "API key env var".into(),
                description:
                    "Environment variable name holding the API key (never stored in plaintext)."
                        .into(),
                kind: SettingKind::String,
                default: SettingValue::String("OPENAI_API_KEY".into()),
            },
            SettingItem {
                key: keys::MAX_STEPS.key.into(),
                label: "Max tool steps".into(),
                description: "Maximum autonomous tool-call steps per turn (M3).".into(),
                kind: SettingKind::Int {
                    min: Some(1),
                    max: Some(20),
                },
                default: SettingValue::Int(8),
            },
            SettingItem {
                key: keys::AUTO_APPROVE_READ.key.into(),
                label: "Auto-approve read tools".into(),
                description: "Allow read-only tools without prompting for confirmation (M3)."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::PANEL_WIDTH.key.into(),
                label: "Panel width".into(),
                description: "Width of the right-hand Agent sidebar panel in columns.".into(),
                kind: SettingKind::Int {
                    min: Some(32),
                    max: Some(100),
                },
                default: SettingValue::Int(52),
            },
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle agent".into(),
                description: "Toggle the right-side Code Agent panel.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>at".into()]),
            },
            SettingItem {
                key: keys::ASK.key.into(),
                label: "Ask agent".into(),
                description: "Open interactive prompt to ask the Code Agent.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>aa".into()]),
            },
            SettingItem {
                key: keys::PRESET.key.into(),
                label: "CLI preset".into(),
                description: "Switch between codex, gemini, and custom CLI presets.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ap".into()]),
            },
            SettingItem {
                key: keys::CLEAR.key.into(),
                label: "Clear agent".into(),
                description: "Clear the current Agent conversation history.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ac".into()]),
            },
            SettingItem {
                key: keys::STOP.key.into(),
                label: "Stop agent".into(),
                description: "Stop the currently running Agent task.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>as".into()]),
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_spec_declares_agent_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "agent");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "backend",
                "cli_preset",
                "cli_cmd",
                "base_url",
                "model",
                "api_key_env",
                "max_steps",
                "auto_approve_read",
                "panel_width",
                "toggle",
                "ask",
                "preset",
                "clear",
                "stop",
            ]
        );
    }
}
