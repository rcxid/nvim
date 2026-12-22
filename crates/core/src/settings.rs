//! Schema-driven plugin settings types and TOML <-> JSON conversion helpers.

use std::marker::PhantomData;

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

/// Zero-overhead strongly-typed setting key linking a key name to its expected value type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingKey<T> {
    pub key: &'static str,
    _ty: PhantomData<T>,
}

impl<T> SettingKey<T> {
    pub const fn new(key: &'static str) -> Self {
        Self {
            key,
            _ty: PhantomData,
        }
    }
}

/// Maps a concrete Rust type to and from [`SettingValue`].
pub trait SettingValueType: Sized {
    const KIND_NAME: &'static str;

    fn from_setting_value(value: SettingValue) -> Option<Self>;
    fn into_setting_value(self) -> SettingValue;
}

impl SettingValueType for bool {
    const KIND_NAME: &'static str = "bool";

    fn from_setting_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::Bool(b) => Some(b),
            _ => None,
        }
    }

    fn into_setting_value(self) -> SettingValue {
        SettingValue::Bool(self)
    }
}

impl SettingValueType for i64 {
    const KIND_NAME: &'static str = "int";

    fn from_setting_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::Int(n) => Some(n),
            _ => None,
        }
    }

    fn into_setting_value(self) -> SettingValue {
        SettingValue::Int(self)
    }
}

impl SettingValueType for String {
    const KIND_NAME: &'static str = "string";

    fn from_setting_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::String(s) => Some(s),
            _ => None,
        }
    }

    fn into_setting_value(self) -> SettingValue {
        SettingValue::String(self)
    }
}

impl SettingValueType for Vec<String> {
    const KIND_NAME: &'static str = "string_list";

    fn from_setting_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::StringList(list) => Some(list),
            SettingValue::String(s) if !s.is_empty() => Some(vec![s]),
            _ => None,
        }
    }

    fn into_setting_value(self) -> SettingValue {
        SettingValue::StringList(self)
    }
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
    fn toml_and_json_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let toml_src = r#"
[plugins.comment]
toggle_line = ["<C-/>", "<C-_>"]
pad_space = true
"#;
        let json = toml_to_json(toml_src)?;
        let parsed: serde_json::Value = serde_json::from_str(&json)?;
        assert_eq!(parsed["plugins"]["comment"]["pad_space"], true);
        assert_eq!(parsed["plugins"]["comment"]["toggle_line"][0], "<C-/>");

        let back_to_toml = json_to_toml(&json)?;
        let reparsed: toml::Value = toml::from_str(&back_to_toml)?;
        assert_eq!(
            reparsed["plugins"]["comment"]["pad_space"].as_bool(),
            Some(true)
        );
        Ok(())
    }

    #[test]
    fn invalid_toml_returns_error() {
        match toml_to_json("[plugins.comment\nbroken") {
            Ok(_) => panic!("invalid TOML should fail"),
            Err(err) => assert!(err.contains("failed to parse TOML")),
        }
    }

    #[test]
    fn schemas_serialize_to_json() -> Result<(), Box<dyn std::error::Error>> {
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
        let json = schemas_to_json(&specs)?;
        let parsed: serde_json::Value = serde_json::from_str(&json)?;
        assert_eq!(parsed[0]["id"], "demo");
        assert_eq!(parsed[0]["settings"][0]["kind"]["type"], "bool");
        Ok(())
    }
}
