//! Pure `git blame --line-porcelain` parser and formatter (zero `mlua`).

use std::{path::Path, process::Command};

use crate::actions::resolve_repo_file;

/// Parsed commit attribution for a single source line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameInfo {
    pub sha: String,
    pub author: String,
    pub time: u64,
    pub summary: String,
    pub is_uncommitted: bool,
}

/// Format a Unix timestamp delta as a compact relative age string (e.g. `3h ago`, `2d ago`).
pub fn format_relative_age(timestamp: u64, now: u64) -> String {
    if timestamp == 0 || timestamp > now {
        return String::new();
    }
    let diff = now - timestamp;
    if diff < 60 {
        "just now".to_string()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else if diff < 86_400 * 30 {
        format!("{}d ago", diff / 86_400)
    } else if diff < 86_400 * 365 {
        format!("{}mo ago", diff / (86_400 * 30))
    } else {
        format!("{}y ago", diff / (86_400 * 365))
    }
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars().take(max_chars.saturating_sub(1)) {
        out.push(ch);
    }
    out.push('…');
    out
}

/// Format a single-line end-of-line inline blame label.
pub fn format_inline_blame(info: &BlameInfo, now: u64) -> String {
    if info.is_uncommitted {
        return "  Not Committed Yet".to_string();
    }
    let age = format_relative_age(info.time, now);
    let summary = truncate_chars(&info.summary, 48);
    if age.is_empty() {
        format!("  {} · {summary}", info.author)
    } else if summary.is_empty() {
        format!("  {} · {age}", info.author)
    } else {
        format!("  {} · {age} · {summary}", info.author)
    }
}

/// Parse the output of `git blame --line-porcelain -L <n>,<n> -- <path>`.
pub fn parse_line_porcelain(raw: &str) -> Option<BlameInfo> {
    let mut lines = raw.lines();
    let header = lines.next()?;
    let sha_full = header.split_whitespace().next()?;
    if sha_full.len() < 7 || !sha_full.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let is_uncommitted = sha_full.bytes().all(|b| b == b'0');
    let sha = sha_full[..7.min(sha_full.len())].to_string();

    let mut author = String::new();
    let mut time = 0u64;
    let mut summary = String::new();

    for line in lines {
        if let Some(rest) = line.strip_prefix("author ") {
            author = rest.to_string();
        } else if let Some(rest) = line.strip_prefix("author-time ") {
            time = rest.trim().parse::<u64>().unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("summary ") {
            summary = rest.to_string();
        }
    }

    if is_uncommitted {
        return Some(BlameInfo {
            sha,
            author: "Not Committed Yet".into(),
            time,
            summary: String::new(),
            is_uncommitted: true,
        });
    }
    if author.is_empty() {
        author = "unknown".into();
    }
    Some(BlameInfo {
        sha,
        author,
        time,
        summary,
        is_uncommitted: false,
    })
}

/// Run `git blame --line-porcelain` for a single 1-based line inside `file_path`.
pub fn blame_line(file_path: &Path, line: usize) -> Option<BlameInfo> {
    if line == 0 {
        return None;
    }
    let repo_file = resolve_repo_file(file_path)?;
    let range = format!("{line},{line}");
    let output = Command::new("git")
        .arg("-C")
        .arg(&repo_file.repo_root)
        .args(["blame", "--line-porcelain", "-L", &range, "--"])
        .arg(&repo_file.rel_path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    parse_line_porcelain(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_committed_and_uncommitted_porcelain_blame() -> Result<(), String> {
        let committed = concat!(
            "8df32a5b894fa17e9d088d20f929c5ec835a6bd7 12 12 1\n",
            "author Alice\n",
            "author-time 1700000000\n",
            "summary feat(git): add blame parser\n",
            "\tlet x = 1;\n",
        );
        let info = parse_line_porcelain(committed).ok_or("expected committed blame")?;
        assert!(!info.is_uncommitted);
        assert_eq!(info.sha, "8df32a5");
        assert_eq!(info.author, "Alice");
        assert_eq!(info.time, 1_700_000_000);
        assert_eq!(
            format_inline_blame(&info, 1_700_007_200),
            "  Alice · 2h ago · feat(git): add blame parser"
        );

        let uncommitted = concat!(
            "0000000000000000000000000000000000000000 5 5 1\n",
            "author Not Committed Yet\n",
            "author-time 1700000000\n",
            "summary Version of foo.rs from foo.rs\n",
            "\tlet y = 2;\n",
        );
        let un = parse_line_porcelain(uncommitted).ok_or("expected uncommitted blame")?;
        assert!(un.is_uncommitted);
        assert_eq!(
            format_inline_blame(&un, 1_700_000_100),
            "  Not Committed Yet"
        );
        Ok(())
    }

    #[test]
    fn formats_relative_age_buckets() {
        assert_eq!(format_relative_age(1000, 1010), "just now");
        assert_eq!(format_relative_age(1000, 1300), "5m ago");
        assert_eq!(format_relative_age(1000, 8200), "2h ago");
        assert_eq!(format_relative_age(1000, 1000 + 86_400 * 3), "3d ago");
        assert_eq!(format_relative_age(0, 1000), "");
    }
}
