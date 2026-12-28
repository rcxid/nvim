//! Pure session filename, metadata, and directory hashing helpers (zero `mlua` dependency).

use serde::{Deserialize, Serialize};

/// Sidecar metadata stored alongside each `<slug>-<hash>.vim` session script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMeta {
    pub name: String,
    pub cwd: String,
    pub updated_at: u64,
    pub buffer_count: i64,
}

/// Default number of session rows displayed per page in the session picker.
pub const SESSION_PAGE_SIZE: usize = 10;

/// Half-open item range `[start, end)` for a clamped 0-based page index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRange {
    pub page: usize,
    pub total_pages: usize,
    pub start: usize,
    pub end: usize,
}

/// Compute a clamped 0-based page range for `total_items` split by `page_size`.
pub fn paginate(total_items: usize, page: usize, page_size: usize) -> PageRange {
    let size = page_size.max(1);
    let total_pages = if total_items == 0 {
        1
    } else {
        total_items.div_ceil(size)
    };
    let clamped_page = page.min(total_pages - 1);
    let start = clamped_page.saturating_mul(size).min(total_items);
    let end = start.saturating_add(size).min(total_items);
    PageRange {
        page: clamped_page,
        total_pages,
        start,
        end,
    }
}

/// Clamp a 0-based cursor row inside the current page length.
pub fn clamp_cursor(cursor: usize, page_len: usize) -> usize {
    if page_len == 0 {
        0
    } else {
        cursor.min(page_len - 1)
    }
}

/// Truncate `text` to at most `max_chars` characters, appending `…` when truncated.
pub fn truncate_ellipsis(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let char_count = text.chars().count();
    if char_count <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars().take(max_chars - 1) {
        out.push(ch);
    }
    out.push('…');
    out
}

/// Format a Unix timestamp delta as a compact relative age label (e.g. `5m`, `3h`, `2d`).
pub fn format_relative_age(updated_at: u64, now: u64) -> String {
    if updated_at == 0 || updated_at > now {
        return String::new();
    }
    let diff = now - updated_at;
    if diff < 60 {
        "now".to_string()
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86_400 {
        format!("{}h", diff / 3600)
    } else if diff < 86_400 * 30 {
        format!("{}d", diff / 86_400)
    } else {
        format!("{}mo", diff / (86_400 * 30))
    }
}

/// Normalize a working directory path consistently across macOS, Linux, and Windows.
fn normalize_dir(dir: &str) -> String {
    let mut s = dir.trim().replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    // Windows drive root like "C:" -> "C:/"
    if s.len() == 2 && s.as_bytes()[0].is_ascii_alphabetic() && s.as_bytes()[1] == b':' {
        s.push('/');
    }
    s
}

/// 64-bit FNV-1a hash (deterministic across Rust versions and platforms).
fn fnv1a_64(input: &str) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    let mut hash = OFFSET_BASIS;
    for byte in input.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Produce a readable ASCII slug for the directory basename.
fn dir_slug(normalized: &str) -> String {
    let base = normalized
        .rsplit('/')
        .find(|p| !p.is_empty())
        .unwrap_or("root");
    let mut slug = String::new();
    let mut prev_dash = false;

    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 32 {
            break;
        }
    }

    while slug.ends_with('-') {
        slug.pop();
    }

    if slug.is_empty() {
        "root".to_string()
    } else {
        slug
    }
}

/// Generate a stable, cross-platform session filename (`<slug>-<hash>.vim`) for `cwd`.
pub fn session_file_name(cwd: &str) -> String {
    let normalized = normalize_dir(cwd);
    let slug = dir_slug(&normalized);
    let hash = fnv1a_64(&normalized);
    format!("{slug}-{hash:016x}.vim")
}

/// Generate the matching sidecar metadata filename (`<slug>-<hash>.json`) for a `.vim` session.
pub fn meta_file_name_for_vim(vim_file: &str) -> String {
    match vim_file.strip_suffix(".vim") {
        Some(stem) => format!("{stem}.json"),
        None => format!("{vim_file}.json"),
    }
}

/// Derive a human-readable display name from a working directory path.
pub fn display_name_from_cwd(cwd: &str) -> String {
    let normalized = normalize_dir(cwd);
    normalized
        .rsplit('/')
        .find(|p| !p.is_empty())
        .unwrap_or("root")
        .to_string()
}

/// Fallback extractor for legacy `.vim` sessions that do not yet have a `.json` sidecar.
pub fn extract_cwd_from_vim(content: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("cd ") {
            let path = rest.trim().replace("\\ ", " ");
            if !path.is_empty() {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_file_name_normalizes_separators_and_trailing_slash() {
        let a = session_file_name("/Users/vision/code/nvim/");
        let b = session_file_name("/Users/vision/code/nvim");
        let c = session_file_name(r"\Users\vision\code\nvim\");
        assert_eq!(a, b);
        assert_eq!(b, c);
        assert!(a.starts_with("nvim-"));
        assert!(a.ends_with(".vim"));
    }

    #[test]
    fn session_file_name_differs_for_different_dirs() {
        let a = session_file_name("/tmp/project-a");
        let b = session_file_name("/tmp/project-b");
        assert_ne!(a, b);
    }

    #[test]
    fn session_file_name_handles_root_and_windows_drive() {
        let root = session_file_name("/");
        assert!(root.starts_with("root-"));
        assert!(root.ends_with(".vim"));

        let win = session_file_name(r"C:\Users\dev\my app\");
        assert!(win.starts_with("my-app-"));
        assert!(win.ends_with(".vim"));
    }

    #[test]
    fn meta_and_legacy_cwd_helpers_work() {
        assert_eq!(
            meta_file_name_for_vim("nvim-0123abcd.vim"),
            "nvim-0123abcd.json"
        );
        assert_eq!(display_name_from_cwd("/Users/vision/code/nvim/"), "nvim");
        let vim = "let SessionLoad = 1\ncd ~/code/my\\ app\nedit init.lua\n";
        assert_eq!(extract_cwd_from_vim(vim).as_deref(), Some("~/code/my app"));
    }

    #[test]
    fn paginate_computes_ranges_and_clamps_page() {
        let empty = paginate(0, 3, 10);
        assert_eq!(empty.page, 0);
        assert_eq!(empty.total_pages, 1);
        assert_eq!(empty.start, 0);
        assert_eq!(empty.end, 0);

        let p0 = paginate(25, 0, 10);
        assert_eq!(p0.page, 0);
        assert_eq!(p0.total_pages, 3);
        assert_eq!(p0.start, 0);
        assert_eq!(p0.end, 10);

        let p2 = paginate(25, 99, 10);
        assert_eq!(p2.page, 2);
        assert_eq!(p2.total_pages, 3);
        assert_eq!(p2.start, 20);
        assert_eq!(p2.end, 25);

        let exact = paginate(20, 1, 10);
        assert_eq!(exact.page, 1);
        assert_eq!(exact.total_pages, 2);
        assert_eq!(exact.start, 10);
        assert_eq!(exact.end, 20);
    }

    #[test]
    fn clamp_cursor_and_formatting_helpers_work() {
        assert_eq!(clamp_cursor(5, 0), 0);
        assert_eq!(clamp_cursor(5, 3), 2);
        assert_eq!(clamp_cursor(1, 5), 1);

        assert_eq!(truncate_ellipsis("short", 10), "short");
        assert_eq!(truncate_ellipsis("abcdefghij", 6), "abcde…");
        assert_eq!(truncate_ellipsis("abc", 1), "…");
        assert_eq!(truncate_ellipsis("abc", 0), "");

        assert_eq!(format_relative_age(1000, 1020), "now");
        assert_eq!(format_relative_age(1000, 1300), "5m");
        assert_eq!(format_relative_age(1000, 8200), "2h");
        assert_eq!(format_relative_age(0, 1000), "");
    }
}
