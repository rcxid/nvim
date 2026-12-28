//! Comment- and formatting-preserving `Cargo.toml` version updater (zero `mlua`).

use std::{collections::HashMap, fs, path::Path};

fn replace_quoted_value(segment: &str, new_ver: &str) -> Option<String> {
    let lead_end = segment.find(|c: char| !c.is_whitespace()).unwrap_or(0);
    let rest = &segment[lead_end..];
    let quote = rest.chars().next().filter(|&c| c == '"' || c == '\'')?;
    let after_open = &rest[quote.len_utf8()..];
    let close_rel = after_open.find(quote)?;
    let suffix = &after_open[close_rel + quote.len_utf8()..];
    Some(format!(
        "{}{quote}{new_ver}{quote}{suffix}",
        &segment[..lead_end]
    ))
}

/// Replace the version string on a single dependency declaration line while preserving
/// comments, spacing, quote style, and other inline keys.
pub fn replace_dep_version_line(line: &str, new_ver: &str) -> Option<String> {
    let (lhs, rhs) = line.split_once('=')?;
    let rhs_trim = rhs.trim_start();
    if rhs_trim.starts_with('"') || rhs_trim.starts_with('\'') {
        let updated_rhs = replace_quoted_value(rhs, new_ver)?;
        return Some(format!("{lhs}={updated_rhs}"));
    }
    if !rhs_trim.starts_with('{') {
        return None;
    }

    // Locate `version = "..."` inside the inline table.
    let mut search_from = 0usize;
    while let Some(rel) = rhs[search_from..].find("version") {
        let pos = search_from + rel;
        let before_ok = pos == 0
            || rhs[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c == '{' || c == ',' || c.is_whitespace());
        let after_kw = pos + "version".len();
        if before_ok && after_kw <= rhs.len() {
            if let Some(eq_rel) = rhs[after_kw..].find('=') {
                let between = &rhs[after_kw..after_kw + eq_rel];
                if between.trim().is_empty() {
                    let val_start = after_kw + eq_rel + 1;
                    let updated_tail = replace_quoted_value(&rhs[val_start..], new_ver)?;
                    return Some(format!("{lhs}={}{updated_tail}", &rhs[..val_start]));
                }
            }
        }
        search_from = after_kw;
    }
    None
}

/// Apply `(0-based line -> new_version)` updates to `manifest_path`, preserving line endings and comments.
pub fn apply_version_updates(
    manifest_path: &Path,
    updates: &HashMap<usize, String>,
) -> Result<usize, String> {
    if updates.is_empty() {
        return Ok(0);
    }
    let content = fs::read_to_string(manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
    let had_trailing_nl = content.ends_with('\n');
    let mut lines: Vec<String> = content.lines().map(ToString::to_string).collect();
    let mut changed = 0usize;

    for (&line_idx, new_ver) in updates {
        let Some(existing) = lines.get(line_idx) else {
            continue;
        };
        if let Some(updated) = replace_dep_version_line(existing, new_ver) {
            if updated != *existing {
                lines[line_idx] = updated;
                changed += 1;
            }
        }
    }

    if changed > 0 {
        let mut out = lines.join("\n");
        if had_trailing_nl {
            out.push('\n');
        }
        fs::write(manifest_path, out)
            .map_err(|e| format!("failed to write {}: {e}", manifest_path.display()))?;
    }
    Ok(changed)
}

fn is_dep_header(line: &str) -> bool {
    let t = line.trim();
    if !(t.starts_with('[') && t.ends_with(']')) {
        return false;
    }
    let section = t[1..t.len() - 1].trim();
    section == "dependencies"
        || section == "dev-dependencies"
        || section == "build-dependencies"
        || section == "workspace.dependencies"
        || section.ends_with(".dependencies")
        || section.ends_with(".dev-dependencies")
        || section.ends_with(".build-dependencies")
}

fn dep_sort_key(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (lhs, _) = trimmed.split_once('=')?;
    let key = lhs.trim().trim_matches('"').trim_matches('\'');
    (!key.is_empty()).then(|| key.to_ascii_lowercase())
}

/// Sort entries alphabetically within each dependency section of `content`.
pub fn sort_dependency_sections(content: &str) -> String {
    let had_trailing_nl = content.ends_with('\n');
    let mut out: Vec<String> = Vec::new();
    let mut in_dep = false;
    let mut block_entries: Vec<(String, String)> = Vec::new();
    let mut trailing_blanks: Vec<String> = Vec::new();

    let flush =
        |out: &mut Vec<String>, entries: &mut Vec<(String, String)>, blanks: &mut Vec<String>| {
            if !entries.is_empty() {
                entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                for (_, line) in entries.drain(..) {
                    out.push(line);
                }
            }
            out.append(blanks);
        };

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_dep {
                flush(&mut out, &mut block_entries, &mut trailing_blanks);
            }
            in_dep = is_dep_header(raw_line);
            out.push(raw_line.to_string());
            continue;
        }
        if !in_dep {
            out.push(raw_line.to_string());
            continue;
        }
        if let Some(key) = dep_sort_key(raw_line) {
            block_entries.push((key, raw_line.to_string()));
        } else if trimmed.is_empty() {
            trailing_blanks.push(raw_line.to_string());
        } else {
            flush(&mut out, &mut block_entries, &mut trailing_blanks);
            out.push(raw_line.to_string());
        }
    }
    if in_dep {
        flush(&mut out, &mut block_entries, &mut trailing_blanks);
    }

    let mut result = out.join("\n");
    if had_trailing_nl {
        result.push('\n');
    }
    result
}

/// Sort dependency sections of `manifest_path` in place. Returns `true` if modified.
pub fn sort_manifest_file(manifest_path: &Path) -> Result<bool, String> {
    let content = fs::read_to_string(manifest_path)
        .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
    let sorted = sort_dependency_sections(&content);
    if sorted == content {
        return Ok(false);
    }
    fs::write(manifest_path, sorted)
        .map_err(|e| format!("failed to write {}: {e}", manifest_path.display()))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_dep_version_line_preserves_formatting_and_comments() {
        assert_eq!(
            replace_dep_version_line(r#"serde_json = "1.0.157" # keep comment"#, "1.0.160"),
            Some(r#"serde_json = "1.0.160" # keep comment"#.to_string())
        );
        assert_eq!(
            replace_dep_version_line(
                r#"serde = { version = "1.0.230", features = ["derive"] }"#,
                "1.0.235"
            ),
            Some(r#"serde = { version = "1.0.235", features = ["derive"] }"#.to_string())
        );
        assert_eq!(
            replace_dep_version_line(r#"mlua = { workspace = true }"#, "0.12.4"),
            None
        );
    }

    #[test]
    fn sort_dependency_sections_sorts_alphabetically_only_dep_tables() {
        let input = "[package]\nname = \"demo\"\nedition = \"2024\"\n\n[dependencies]\nz = \"1.0\"\na = \"2.0\"\nm = { workspace = true }\n";
        let expected = "[package]\nname = \"demo\"\nedition = \"2024\"\n\n[dependencies]\na = \"2.0\"\nm = { workspace = true }\nz = \"1.0\"\n";
        assert_eq!(sort_dependency_sections(input), expected);
    }
}
