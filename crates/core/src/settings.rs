//! Schema-driven plugin settings types and TOML <-> JSON conversion helpers.

use serde::{Deserialize, Serialize};

/// Describes the type of a setting item and determines how the Settings UI renders it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SettingKind {
    Bool,
    String,
    StringList,
    Int { min: Option<i64>, max: Option<i64> },
    Enum { options: Vec<String> },
    Keymap { modes: Vec<String> },
}

/// A concrete value for a setting item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingValue {
    Bool(bool),
    Int(i64),
    String(String),
    StringList(Vec<String>),
}

/// Schema description for a single configurable setting inside a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingItem {
    pub key: String,
    pub label: String,
    pub description: String,
    pub kind: SettingKind,
    pub default: SettingValue,
}

/// Schema description exposed by a plugin to the Settings UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginSpec {
    pub id: String,
    pub name: String,
    pub settings: Vec<SettingItem>,
}

/// Convert a TOML document string into a JSON string.
pub fn toml_to_json(input: &str) -> Result<String, String> {
    let value: toml::Value =
        toml::from_str(input).map_err(|e| format!("failed to parse TOML: {e}"))?;
    serde_json::to_string(&value).map_err(|e| format!("failed to serialize JSON: {e}"))
}

/// Convert a JSON document string into a pretty-printed TOML string.
pub fn json_to_toml(input: &str) -> Result<String, String> {
    let value: toml::Value =
        serde_json::from_str(input).map_err(|e| format!("failed to parse JSON: {e}"))?;
    toml::to_string_pretty(&value).map_err(|e| format!("failed to serialize TOML: {e}"))
}

/// Serialize a list of plugin specifications to a JSON string.
pub fn schemas_to_json(specs: &[PluginSpec]) -> Result<String, String> {
    serde_json::to_string(specs).map_err(|e| format!("failed to serialize schemas: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toml_and_json_round_trip() {
        let toml_src = r#"
[plugins.comment]
toggle_line = ["<C-/>", "<C-_>"]
pad_space = true
"#;
        let json = toml_to_json(toml_src).expect("toml_to_json should succeed");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed["plugins"]["comment"]["pad_space"], true);
        assert_eq!(parsed["plugins"]["comment"]["toggle_line"][0], "<C-/>");

        let back_to_toml = json_to_toml(&json).expect("json_to_toml should succeed");
        let reparsed: toml::Value = toml::from_str(&back_to_toml).expect("valid toml");
        assert_eq!(
            reparsed["plugins"]["comment"]["pad_space"].as_bool(),
            Some(true)
        );
    }

    #[test]
    fn invalid_toml_returns_error() {
        let err = toml_to_json("[plugins.comment\nbroken").expect_err("should fail");
        assert!(err.contains("failed to parse TOML"));
    }

    #[test]
    fn schemas_serialize_to_json() {
        let specs = vec![PluginSpec {
            id: "demo".into(),
            name: "Demo".into(),
            settings: vec![SettingItem {
                key: "enabled".into(),
                label: "Enabled".into(),
                description: "Enable demo plugin".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            }],
        }];
        let json = schemas_to_json(&specs).expect("schemas_to_json should succeed");
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed[0]["id"], "demo");
        assert_eq!(parsed[0]["settings"][0]["kind"]["type"], "bool");
    }
}
