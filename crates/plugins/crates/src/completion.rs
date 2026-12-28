//! Pure-Rust completion engine for `Cargo.toml` (`version`, `features`, option keys; zero `mlua`).

use std::{
    collections::HashSet,
    time::{Duration, SystemTime},
};

use crate::index::{CrateVersionInfo, is_in_cooldown, latest_version, parse_semver};

/// Static list of valid inline-table keys inside Cargo dependency entries.
const OPTION_KEYS: &[&str] = &[
    "version",
    "features",
    "default-features",
    "optional",
    "workspace",
    "path",
    "git",
    "branch",
    "tag",
    "rev",
    "package",
    "registry",
];

const WORKSPACE_EXCLUSIVE_KEYS: &[&str] = &["version", "path", "git", "branch", "tag", "rev"];

/// Single completion popup item mapped to `vim.fn.complete()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub word: String,
    pub menu: String,
}

/// Detected completion context at the insert-mode cursor inside a dependency line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionRequest {
    /// 1-based byte column where Neovim replaces the completion prefix.
    pub start_col_1based: i64,
    pub kind: CompletionKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionKind {
    OptionKey {
        prefix: String,
        existing_keys: HashSet<String>,
        has_workspace: bool,
    },
    Version {
        alias: String,
        package: String,
        prefix: String,
    },
    Feature {
        alias: String,
        package: String,
        declared_version: Option<String>,
        prefix: String,
        existing_features: HashSet<String>,
    },
}

fn clamp_char_boundary(s: &str, col_bytes: usize) -> usize {
    let mut idx = col_bytes.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn extract_inline_string(body: &str, key: &str) -> Option<String> {
    for part in body.split(',') {
        let Some((k, v)) = part.split_once('=') else {
            continue;
        };
        if k.trim() == key {
            let trimmed = v.trim();
            if let Some(rest) = trimmed.strip_prefix('"') {
                return rest.find('"').map(|e| rest[..e].to_string());
            }
            if let Some(rest) = trimmed.strip_prefix('\'') {
                return rest.find('\'').map(|e| rest[..e].to_string());
            }
        }
    }
    None
}

fn collect_inline_keys(body: &str) -> HashSet<String> {
    let mut keys = HashSet::new();
    for part in body.split(',') {
        if let Some((k, _)) = part.split_once('=') {
            let key = k.trim();
            if !key.is_empty() {
                keys.insert(key.to_string());
            }
        }
    }
    keys
}

fn collect_quoted_items(slice: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut in_quote = false;
    let mut start = 0usize;
    for (idx, ch) in slice.char_indices() {
        if ch == '"' || ch == '\'' {
            if in_quote {
                let item = slice[start..idx].trim();
                if !item.is_empty() {
                    out.insert(item.to_string());
                }
                in_quote = false;
            } else {
                start = idx + ch.len_utf8();
                in_quote = true;
            }
        }
    }
    out
}

/// Detect whether `col_bytes` on `line` is inside a `version`, `features`, or option-key slot.
pub fn detect_completion(line: &str, col_bytes: usize) -> Option<CompletionRequest> {
    let cursor = clamp_char_boundary(line, col_bytes);
    let before = &line[..cursor];
    let (lhs, rhs_before) = before.split_once('=')?;
    let alias = lhs.trim().trim_matches('"').trim_matches('\'').to_string();
    if alias.is_empty() || alias.contains('.') {
        return None;
    }
    let full_rhs = line.split_once('=')?.1;
    let rhs_trim = rhs_before.trim_start();

    // Case 1: simple string dependency `dep = "1.0|"`
    if let Some(after_q) = rhs_trim.strip_prefix('"') {
        if !after_q.contains('"') {
            let start = cursor - after_q.len();
            return Some(CompletionRequest {
                start_col_1based: i64::try_from(start + 1).ok()?,
                kind: CompletionKind::Version {
                    package: alias.clone(),
                    alias,
                    prefix: after_q.to_string(),
                },
            });
        }
    }

    // Inline table `{ ... }`
    let brace_rel = rhs_before.find('{')?;
    let inside_before = &rhs_before[brace_rel + 1..];
    let inner_full = full_rhs
        .find('{')
        .map(|s| &full_rhs[s + 1..])
        .unwrap_or(inside_before);
    let inner_full = inner_full
        .rfind('}')
        .map(|e| &inner_full[..e])
        .unwrap_or(inner_full);

    let package = extract_inline_string(inner_full, "package").unwrap_or_else(|| alias.clone());
    let declared_version = extract_inline_string(inner_full, "version");

    // Case 2: inside `features = [ ... "|`
    if let Some(feat_pos) = inside_before.rfind("features") {
        let after_feat = &inside_before[feat_pos + "features".len()..];
        if let Some(eq_pos) = after_feat.find('=') {
            let after_eq = &after_feat[eq_pos + 1..];
            if let Some(br_pos) = after_eq.find('[') {
                let in_arr = &after_eq[br_pos + 1..];
                if !in_arr.contains(']') {
                    if let Some(q_pos) = in_arr.rfind('"') {
                        let prefix = &in_arr[q_pos + 1..];
                        let start = cursor - prefix.len();
                        let existing_features = collect_quoted_items(&in_arr[..q_pos]);
                        return Some(CompletionRequest {
                            start_col_1based: i64::try_from(start + 1).ok()?,
                            kind: CompletionKind::Feature {
                                alias,
                                package,
                                declared_version,
                                prefix: prefix.to_string(),
                                existing_features,
                            },
                        });
                    }
                }
            }
        }
    }

    // Case 3: inside `version = "|`
    if let Some(ver_pos) = inside_before.rfind("version") {
        let after_ver = &inside_before[ver_pos + "version".len()..];
        if let Some(eq_pos) = after_ver.find('=') {
            let after_eq = after_ver[eq_pos + 1..].trim_start();
            if let Some(prefix) = after_eq.strip_prefix('"') {
                if !prefix.contains('"') {
                    let start = cursor - prefix.len();
                    return Some(CompletionRequest {
                        start_col_1based: i64::try_from(start + 1).ok()?,
                        kind: CompletionKind::Version {
                            alias,
                            package,
                            prefix: prefix.to_string(),
                        },
                    });
                }
            }
        }
    }

    // Case 4: option key inside `{ ... | }` (after `{` or `,`, before `=`)
    let segment = inside_before
        .rsplit(',')
        .next()
        .unwrap_or(inside_before)
        .trim_start();
    if !segment.contains('=') && !segment.contains('[') && !segment.contains('"') {
        let prefix = segment.trim_end();
        if prefix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            let start = cursor - prefix.len();
            let existing_keys = collect_inline_keys(inner_full);
            let has_workspace = existing_keys.contains("workspace");
            return Some(CompletionRequest {
                start_col_1based: i64::try_from(start + 1).ok()?,
                kind: CompletionKind::OptionKey {
                    prefix: prefix.to_string(),
                    existing_keys,
                    has_workspace,
                },
            });
        }
    }

    None
}

/// Build option-key completion items, excluding already-present and mutually exclusive keys.
pub fn option_candidates(
    prefix: &str,
    existing_keys: &HashSet<String>,
    has_workspace: bool,
) -> Vec<CompletionItem> {
    OPTION_KEYS
        .iter()
        .filter(|&&k| k.starts_with(prefix))
        .filter(|&&k| !existing_keys.contains(k))
        .filter(|&&k| !has_workspace || !WORKSPACE_EXCLUSIVE_KEYS.contains(&k))
        .map(|&k| CompletionItem {
            word: k.to_string(),
            menu: "[option]".to_string(),
        })
        .collect()
}

/// Build semver-sorted version completion items from cached index records.
pub fn version_candidates(
    versions: &[CrateVersionInfo],
    prefix: &str,
    show_prerelease: bool,
    min_publish_age: Option<Duration>,
) -> Vec<CompletionItem> {
    let now = SystemTime::now();
    let mut items: Vec<(Option<crate::index::Semver>, &CrateVersionInfo)> = versions
        .iter()
        .filter(|v| v.vers.starts_with(prefix))
        .filter(|v| !is_in_cooldown(v, min_publish_age, now))
        .filter_map(|v| {
            let sem = parse_semver(&v.vers);
            if !show_prerelease && sem.as_ref().is_some_and(|s| s.is_prerelease()) {
                return None;
            }
            Some((sem, v))
        })
        .collect();
    items.sort_by(|a, b| b.0.cmp(&a.0));
    items
        .into_iter()
        .take(50)
        .map(|(_, v)| CompletionItem {
            word: v.vers.clone(),
            menu: if v.yanked {
                "[yanked]".to_string()
            } else {
                "[version]".to_string()
            },
        })
        .collect()
}

/// Build feature completion items for `declared_version` (or latest non-yanked version).
pub fn feature_candidates(
    versions: &[CrateVersionInfo],
    declared_version: Option<&str>,
    prefix: &str,
    existing_features: &HashSet<String>,
) -> Vec<CompletionItem> {
    let target = declared_version
        .and_then(|dv| {
            let clean = dv.trim().trim_start_matches(['^', '~', '=']);
            versions.iter().find(|v| v.vers == clean)
        })
        .or_else(|| {
            latest_version(versions, false, None)
                .and_then(|lat| versions.iter().find(|v| v.vers == lat))
        });
    let Some(ver) = target else {
        return Vec::new();
    };
    ver.features
        .keys()
        .filter(|f| f.starts_with(prefix) && !existing_features.contains(f.as_str()))
        .map(|f| CompletionItem {
            word: f.clone(),
            menu: "[feature]".to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn detect_option_key_and_filter_workspace_exclusions() {
        let line = "serde = { v }";
        let req = detect_completion(line, 11);
        let Some(CompletionRequest {
            kind:
                CompletionKind::OptionKey {
                    prefix,
                    existing_keys,
                    has_workspace,
                },
            ..
        }) = req
        else {
            panic!("expected option key completion");
        };
        assert_eq!(prefix, "v");
        let items = option_candidates(&prefix, &existing_keys, has_workspace);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].word, "version");

        let mut ws_keys = HashSet::new();
        ws_keys.insert("workspace".to_string());
        assert!(option_candidates("v", &ws_keys, true).is_empty());
    }

    #[test]
    fn detect_version_and_feature_contexts() {
        let vline = r#"serde = { version = "1.0" }"#;
        let vreq = detect_completion(vline, 24);
        assert!(matches!(
            vreq.map(|r| r.kind),
            Some(CompletionKind::Version { prefix, .. }) if prefix == "1.0"
        ));

        let fline = r#"serde = { version = "1.0.230", features = ["der"] }"#;
        let freq = detect_completion(fline, 47);
        assert!(matches!(
            freq.map(|r| r.kind),
            Some(CompletionKind::Feature { prefix, .. }) if prefix == "der"
        ));
    }

    #[test]
    fn feature_candidates_filters_existing() {
        let mut features = BTreeMap::new();
        features.insert("derive".to_string(), Vec::new());
        features.insert("default".to_string(), Vec::new());
        let versions = vec![CrateVersionInfo {
            vers: "1.0.230".into(),
            yanked: false,
            features,
            pubtime: None,
        }];
        let mut existing = HashSet::new();
        existing.insert("default".to_string());
        let out = feature_candidates(&versions, Some("1.0.230"), "", &existing);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].word, "derive");
    }
}
