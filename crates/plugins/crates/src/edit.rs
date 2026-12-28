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
}
