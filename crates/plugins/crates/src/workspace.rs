//! Workspace-wide `Cargo.toml` and `Cargo.lock` parser with exact line tracking (zero `mlua`).

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// Single dependency declaration located inside a `Cargo.toml` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredDep {
    /// 0-based line index in the file where the dependency is declared.
    pub line: usize,
    /// Table header section (e.g. `dependencies`, `workspace.dependencies`).
    pub section: String,
    /// Key name used in TOML (`dep_a`).
    pub alias: String,
    /// Actual crates.io package name (differs from `alias` when `package = "..."` is set).
    pub package: String,
    /// Explicit version requirement if declared.
    pub version: Option<String>,
    /// True when declared with `workspace = true`.
    pub workspace: bool,
    /// True when declared as a local `path` dependency.
    pub is_path: bool,
    /// True when declared as a `git` dependency.
    pub is_git: bool,
}

/// Aggregated workspace information resolved from the root `Cargo.toml` and `Cargo.lock`.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceInfo {
    pub root_manifest: Option<PathBuf>,
    pub workspace_deps: HashMap<String, DeclaredDep>,
    pub locked_versions: HashMap<String, Vec<String>>,
    pub file_deps: Vec<DeclaredDep>,
}

fn is_dependency_section(section: &str) -> bool {
    let trimmed = section.trim();
    trimmed == "dependencies"
        || trimmed == "dev-dependencies"
        || trimmed == "build-dependencies"
        || trimmed == "workspace.dependencies"
        || trimmed.ends_with(".dependencies")
        || trimmed.ends_with(".dev-dependencies")
        || trimmed.ends_with(".build-dependencies")
}

fn parse_string_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        let end = rest.find('\'')?;
        return Some(rest[..end].to_string());
    }
    None
}

fn parse_inline_kv(body: &str, key: &str) -> Option<String> {
    let inner = body.trim().strip_prefix('{')?.strip_suffix('}')?;
    for part in inner.split(',') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        if k.trim() == key {
            return Some(v.trim().to_string());
        }
    }
    None
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_double && !in_single => return &line[..idx],
            _ => {}
        }
    }
    line
}

/// Parse declared dependencies from `Cargo.toml` text while preserving exact 0-based line numbers.
pub fn parse_cargo_toml_str(content: &str) -> Vec<DeclaredDep> {
    let mut deps = Vec::new();
    let mut current_section = String::new();

    for (line_idx, raw_line) in content.lines().enumerate() {
        let line = strip_inline_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let inner = line[1..line.len() - 1].trim();
            current_section = inner.to_string();
            continue;
        }
        if !is_dependency_section(&current_section) {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let alias = lhs.trim().trim_matches('"').trim_matches('\'').to_string();
        if alias.is_empty() || alias.contains('.') {
            continue;
        }
        let value = rhs.trim();
        if let Some(version) = parse_string_value(value) {
            deps.push(DeclaredDep {
                line: line_idx,
                section: current_section.clone(),
                package: alias.clone(),
                alias,
                version: Some(version),
                workspace: false,
                is_path: false,
                is_git: false,
            });
            continue;
        }
        if value.starts_with('{') && value.ends_with('}') {
            let version = parse_inline_kv(value, "version").and_then(|v| parse_string_value(&v));
            let package = parse_inline_kv(value, "package")
                .and_then(|v| parse_string_value(&v))
                .unwrap_or_else(|| alias.clone());
            let workspace = parse_inline_kv(value, "workspace").is_some_and(|v| v == "true");
            let is_path = parse_inline_kv(value, "path").is_some();
            let is_git = parse_inline_kv(value, "git").is_some();
            deps.push(DeclaredDep {
                line: line_idx,
                section: current_section.clone(),
                alias,
                package,
                version,
                workspace,
                is_path,
                is_git,
            });
        }
    }
    deps
}

/// Parse locked package versions from `Cargo.lock` text.
pub fn parse_cargo_lock_str(content: &str) -> HashMap<String, Vec<String>> {
    let mut locked: HashMap<String, Vec<String>> = HashMap::new();
    let mut in_package = false;
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;

    let flush =
        |map: &mut HashMap<String, Vec<String>>, n: &mut Option<String>, v: &mut Option<String>| {
            if let (Some(pkg), Some(ver)) = (n.take(), v.take()) {
                let list = map.entry(pkg).or_default();
                if !list.iter().any(|existing| existing == &ver) {
                    list.push(ver);
                }
            }
        };

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line == "[[package]]" {
            flush(&mut locked, &mut name, &mut version);
            in_package = true;
            continue;
        }
        if !in_package {
            continue;
        }
        if line.starts_with('[') {
            flush(&mut locked, &mut name, &mut version);
            in_package = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("name") {
            if let Some((_, val)) = rest.split_once('=') {
                name = parse_string_value(val);
            }
        } else if let Some(rest) = line.strip_prefix("version") {
            if let Some((_, val)) = rest.split_once('=') {
                version = parse_string_value(val);
            }
        }
    }
    flush(&mut locked, &mut name, &mut version);
    locked
}

/// Iteratively walk ancestors of `manifest_path` to find the nearest `Cargo.toml` declaring `[workspace]`.
pub fn find_workspace_root(manifest_path: &Path) -> Option<PathBuf> {
    let mut dir = manifest_path.parent();
    while let Some(current) = dir {
        let candidate = current.join("Cargo.toml");
        if candidate.is_file() {
            if let Ok(content) = fs::read_to_string(&candidate) {
                if content.lines().any(|l| {
                    let t = l.trim();
                    t == "[workspace]" || t.starts_with("[workspace.")
                }) {
                    return Some(candidate);
                }
            }
        }
        dir = current.parent();
    }
    None
}

/// Load workspace metadata and declared dependencies for `manifest_path`.
pub fn load_workspace(manifest_path: &Path) -> WorkspaceInfo {
    let file_deps = fs::read_to_string(manifest_path)
        .map(|s| parse_cargo_toml_str(&s))
        .unwrap_or_default();

    let root_manifest = find_workspace_root(manifest_path);
    let mut workspace_deps = HashMap::new();
    let mut locked_versions = HashMap::new();

    if let Some(ref root_path) = root_manifest {
        if let Ok(root_content) = fs::read_to_string(root_path) {
            for dep in parse_cargo_toml_str(&root_content) {
                if dep.section == "workspace.dependencies" {
                    workspace_deps.insert(dep.alias.clone(), dep);
                }
            }
        }
        if let Some(root_dir) = root_path.parent() {
            let lock_path = root_dir.join("Cargo.lock");
            if let Ok(lock_content) = fs::read_to_string(lock_path) {
                locked_versions = parse_cargo_lock_str(&lock_content);
            }
        }
    } else if let Some(dir) = manifest_path.parent() {
        let lock_path = dir.join("Cargo.lock");
        if let Ok(lock_content) = fs::read_to_string(lock_path) {
            locked_versions = parse_cargo_lock_str(&lock_content);
        }
    }

    WorkspaceInfo {
        root_manifest,
        workspace_deps,
        locked_versions,
        file_deps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cargo_toml_tracks_workspace_and_direct_deps() {
        let sample = r#"
[workspace.dependencies]
serde = { version = "1.0.230", features = ["derive"] }
serde_json = "1.0.157"
nvim_sdk = { path = "crates/sdk" }

[dependencies]
mlua = { workspace = true }
my_json = { package = "serde_json", version = "1.0.157" }
"#;
        let deps = parse_cargo_toml_str(sample);
        assert_eq!(deps.len(), 5);
        assert_eq!(deps[0].alias, "serde");
        assert_eq!(deps[0].version.as_deref(), Some("1.0.230"));
        assert!(deps[2].is_path);
        assert!(deps[3].workspace);
        assert_eq!(deps[4].alias, "my_json");
        assert_eq!(deps[4].package, "serde_json");
    }

    #[test]
    fn parse_cargo_lock_extracts_versions() {
        let lock = r#"
[[package]]
name = "serde"
version = "1.0.230"

[[package]]
name = "serde_json"
version = "1.0.157"
"#;
        let map = parse_cargo_lock_str(lock);
        assert_eq!(map.get("serde"), Some(&vec!["1.0.230".to_string()]));
        assert_eq!(map.get("serde_json"), Some(&vec!["1.0.157".to_string()]));
    }
}
