//! Pure Rust key token splitter and prefix hint grouper (zero `mlua`).

use std::collections::BTreeMap;

/// Normalized mapping entry collected from Neovim global/buffer keymaps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawMapping {
    pub lhs: String,
    pub desc: String,
}

/// Single hint item displayed in the `which_key` grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HintEntry {
    pub key: String,
    pub label: String,
    pub is_group: bool,
}

/// Split a `keytrans`-normalized key sequence into individual tokens (e.g. `<Space>gp` -> `["<Space>", "g", "p"]`).
pub fn split_key_tokens(lhs: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = lhs.chars().collect();
    let mut i = 0usize;

    while i < chars.len() {
        if chars[i] == '<' {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == '>') {
                let end = i + 1 + rel_end;
                let tok: String = chars[i..=end].iter().collect();
                tokens.push(tok);
                i = end + 1;
                continue;
            }
        }
        tokens.push(chars[i].to_string());
        i += 1;
    }

    tokens
}

/// Return `true` if `full` starts with `prefix`.
pub fn starts_with_tokens(full: &[String], prefix: &[String]) -> bool {
    full.len() >= prefix.len() && full[..prefix.len()] == *prefix
}

struct ParsedDesc<'a> {
    plugin: Option<&'a str>,
    body: &'a str,
}

/// Extract an optional `[PluginName]` prefix tag emitted by `nvim_sdk::settings`.
fn split_desc(desc: &str) -> ParsedDesc<'_> {
    let trimmed = desc.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let tag = rest[..end].trim();
            let body = rest[end + 1..].trim();
            if !tag.is_empty() {
                return ParsedDesc {
                    plugin: Some(tag),
                    body,
                };
            }
        }
    }
    ParsedDesc {
        plugin: None,
        body: trimmed,
    }
}

/// Aggregate all next-key hints matching `prefix_tokens`.
pub fn collect_hints(mappings: &[RawMapping], prefix_tokens: &[String]) -> Vec<HintEntry> {
    struct Bucket {
        count: usize,
        leaf_desc: Option<String>,
        plugins: Vec<String>,
    }

    let mut buckets: BTreeMap<String, Bucket> = BTreeMap::new();
    for map in mappings {
        let tokens = split_key_tokens(&map.lhs);
        if tokens.len() <= prefix_tokens.len() || !starts_with_tokens(&tokens, prefix_tokens) {
            continue;
        }
        let next = tokens[prefix_tokens.len()].clone();
        let is_exact_leaf = tokens.len() == prefix_tokens.len() + 1;
        let parsed = split_desc(&map.desc);
        let entry = buckets.entry(next).or_insert(Bucket {
            count: 0,
            leaf_desc: None,
            plugins: Vec::new(),
        });
        entry.count += 1;
        if let Some(tag) = parsed.plugin {
            if !entry.plugins.iter().any(|p| p == tag) {
                entry.plugins.push(tag.to_string());
            }
        }
        if is_exact_leaf {
            let label = if parsed.body.is_empty() {
                "mapping".to_string()
            } else {
                parsed.body.to_string()
            };
            entry.leaf_desc = Some(label);
        }
    }

    let mut hints: Vec<HintEntry> = buckets
        .into_iter()
        .map(|(key, bucket)| {
            if bucket.count == 1 {
                if let Some(desc) = bucket.leaf_desc {
                    return HintEntry {
                        key,
                        label: desc,
                        is_group: false,
                    };
                }
            }
            let group_name = match bucket.plugins.as_slice() {
                [] => "group".to_string(),
                [only] => only.clone(),
                [first, second] => format!("{first}/{second}"),
                [first, rest @ ..] => format!("{first}+{}", rest.len()),
            };
            HintEntry {
                key,
                label: format!("+{group_name} ({})", bucket.count),
                is_group: true,
            }
        })
        .collect();

    hints.sort_by(|a, b| b.is_group.cmp(&a.is_group).then_with(|| a.key.cmp(&b.key)));
    hints
}

/// Check whether `prefix_tokens` matches an exact mapping in `mappings`.
pub fn has_exact_mapping(mappings: &[RawMapping], prefix_tokens: &[String]) -> bool {
    mappings
        .iter()
        .any(|m| split_key_tokens(&m.lhs).as_slice() == prefix_tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_angle_bracket_and_plain_tokens() {
        assert_eq!(split_key_tokens("<Space>gp"), vec!["<Space>", "g", "p"]);
        assert_eq!(split_key_tokens("<C-/>"), vec!["<C-/>"]);
    }

    #[test]
    fn collects_leaf_and_grouped_hints_under_prefix() {
        let mappings = vec![
            RawMapping {
                lhs: "<Space>ff".into(),
                desc: "[Finder] Find files".into(),
            },
            RawMapping {
                lhs: "<Space>fg".into(),
                desc: "[Finder] Live grep".into(),
            },
            RawMapping {
                lhs: "<Space>gp".into(),
                desc: "[Git] Preview hunk".into(),
            },
            RawMapping {
                lhs: "<Space>e".into(),
                desc: "[Tree] Toggle tree".into(),
            },
        ];

        let root = collect_hints(&mappings, &["<Space>".into()]);
        assert_eq!(root.len(), 3);
        assert_eq!(
            root[0],
            HintEntry {
                key: "f".into(),
                label: "+Finder (2)".into(),
                is_group: true,
            }
        );
        assert_eq!(
            root[1],
            HintEntry {
                key: "g".into(),
                label: "+Git (1)".into(),
                is_group: true,
            }
        );
        assert_eq!(
            root[2],
            HintEntry {
                key: "e".into(),
                label: "Toggle tree".into(),
                is_group: false,
            }
        );

        let sub = collect_hints(&mappings, &["<Space>".into(), "f".into()]);
        assert_eq!(sub.len(), 2);
        assert!(!sub[0].is_group);
        assert_eq!(sub[0].key, "f");
        assert_eq!(sub[0].label, "Find files");
        assert_eq!(sub[1].key, "g");
    }
}
