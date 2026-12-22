//! Iterative project file collector and lightweight fuzzy matcher for `nvim_core`.

pub mod lua;

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

pub use lua::FinderPlugin;
use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

const IGNORED_DIRS: &[&str] = &[".git", "target", "node_modules"];

/// A single matched file returned by `match_files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchItem {
    pub rel_path: String,
    pub score: i32,
}

/// A single matched line returned by `grep_files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrepItem {
    pub rel_path: String,
    pub line: usize,
    pub col: usize,
    pub text: String,
}

/// Result of reading a file preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewContent {
    Text(Vec<String>),
    Binary,
}

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "finder";

/// Strongly-typed setting keys declared by the `finder` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const FILES: SettingKey<Vec<String>> = SettingKey::new("files");
    pub const GREP: SettingKey<Vec<String>> = SettingKey::new("grep");
    pub const MAX_RESULTS: SettingKey<i64> = SettingKey::new("max_results");
    pub const PREVIEW_LINES: SettingKey<i64> = SettingKey::new("preview_lines");
    pub const SHOW_HIDDEN: SettingKey<bool> = SettingKey::new("show_hidden");
    pub const SKIP_BINARY: SettingKey<bool> = SettingKey::new("skip_binary");
}

/// Returns the settings schema declared by the `finder` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Finder".into(),
        settings: vec![
            SettingItem {
                key: keys::FILES.key.into(),
                label: "Find files".into(),
                description: "Open the fuzzy file finder with live preview.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>ff".into()]),
            },
            SettingItem {
                key: keys::GREP.key.into(),
                label: "Live grep".into(),
                description: "Search file contents across the project with line preview.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>fg".into()]),
            },
            SettingItem {
                key: keys::MAX_RESULTS.key.into(),
                label: "Max results".into(),
                description: "Maximum number of matched files displayed in the list.".into(),
                kind: SettingKind::Int {
                    min: Some(10),
                    max: Some(500),
                },
                default: SettingValue::Int(100),
            },
            SettingItem {
                key: keys::PREVIEW_LINES.key.into(),
                label: "Preview lines".into(),
                description: "Maximum number of lines loaded in the right-hand preview pane."
                    .into(),
                kind: SettingKind::Int {
                    min: Some(20),
                    max: Some(500),
                },
                default: SettingValue::Int(200),
            },
            SettingItem {
                key: keys::SHOW_HIDDEN.key.into(),
                label: "Show hidden files".into(),
                description: "Include dotfiles in search results (.git, target, node_modules remain ignored).".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::SKIP_BINARY.key.into(),
                label: "Skip binary preview".into(),
                description: "Avoid previewing binary or non-UTF-8 files in the preview pane.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
        ],
    }
}

fn is_ignored_dir(name: &str) -> bool {
    IGNORED_DIRS.contains(&name)
}

/// Collect relative file paths under `root` using explicit-stack iterative DFS (no recursion).
pub fn collect_files(root: &str, show_hidden: bool) -> Vec<String> {
    let root_path = Path::new(root);
    if !root_path.is_dir() {
        return Vec::new();
    }

    let mut stack: Vec<PathBuf> = vec![root_path.to_path_buf()];
    let mut visited: HashSet<PathBuf> = HashSet::new();
    let mut files: Vec<String> = Vec::new();

    while let Some(dir) = stack.pop() {
        if !visited.insert(dir.clone()) {
            continue;
        }
        let Ok(read_dir) = fs::read_dir(&dir) else {
            continue;
        };

        let mut subdirs: Vec<PathBuf> = Vec::new();
        for entry in read_dir.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !is_ignored_dir(&name) {
                    subdirs.push(path);
                }
            } else if ft.is_file() {
                if let Ok(rel) = path.strip_prefix(root_path) {
                    files.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        stack.extend(subdirs);
    }

    files.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    files
}

fn is_boundary(prev: Option<char>) -> bool {
    matches!(prev, None | Some('/' | '_' | '-' | '.' | ' '))
}

fn score_subsequence(candidate: &str, query: &str, basename_start: usize) -> Option<i32> {
    let query_chars: Vec<char> = query.chars().map(|c| c.to_ascii_lowercase()).collect();
    let cand_chars: Vec<char> = candidate.chars().collect();
    let raw_query_chars: Vec<char> = query.chars().collect();

    let mut qi = 0;
    let mut score = 0i32;
    let mut last_match: Option<usize> = None;

    for (ci, ch) in cand_chars.iter().enumerate() {
        if qi >= query_chars.len() {
            break;
        }
        let lower = ch.to_ascii_lowercase();
        if lower != query_chars[qi] {
            continue;
        }

        let mut bonus = 10;
        if let Some(prev_idx) = last_match {
            if ci == prev_idx + 1 {
                bonus += 15; // consecutive match
            } else {
                // safe: clamped to 0..=8 before casting to i32.
                bonus -= ((ci - prev_idx - 1).min(8)) as i32;
            }
        } else if ci == 0 || ci == basename_start {
            bonus += 12; // start of path or basename
        }

        let prev_char = if ci > 0 {
            Some(cand_chars[ci - 1])
        } else {
            None
        };
        if is_boundary(prev_char) {
            bonus += 10;
        }
        if ci >= basename_start {
            bonus += 8; // prefer matches in filename over directory path
        }
        if *ch == raw_query_chars[qi] {
            bonus += 1; // exact case match tie-breaker
        }

        score += bonus;
        last_match = Some(ci);
        qi += 1;
    }

    if qi == query_chars.len() {
        Some(score)
    } else {
        None
    }
}

/// Compute a fuzzy subsequence match score (higher is better), or `None` if no match.
pub fn fuzzy_score(candidate: &str, query: &str) -> Option<i32> {
    let q = query.trim();
    if q.is_empty() {
        return Some(0);
    }

    let basename_start = candidate
        .rfind('/')
        .map_or(0, |idx| candidate[..=idx].chars().count());
    let basename = candidate.rsplit('/').next().unwrap_or(candidate);

    // Evaluate both full-path match and basename-only match so directory letters
    // (like `f`/`i` in `config/finder.lua`) never steal a clean filename match.
    let full_score = score_subsequence(candidate, q, basename_start);
    let base_score = score_subsequence(basename, q, 0).map(|s| s + 20);
    let mut score = match (full_score, base_score) {
        (Some(a), Some(b)) => a.max(b),
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };

    let stem = basename.split('.').next().unwrap_or(basename);
    if stem.eq_ignore_ascii_case(q) {
        score += 20;
    }
    // safe: clamped to 0..=60 before casting to i32.
    score -= (candidate.chars().count().min(60) as i32) / 4;
    Some(score)
}

/// Filter, score, and sort candidate file paths against `query`.
pub fn match_files(files: &[String], query: &str, max_results: usize) -> Vec<MatchItem> {
    if max_results == 0 {
        return Vec::new();
    }

    let mut matches: Vec<MatchItem> = files
        .iter()
        .filter_map(|rel| {
            fuzzy_score(rel, query).map(|score| MatchItem {
                rel_path: rel.clone(),
                score,
            })
        })
        .collect();

    if query.trim().is_empty() {
        matches.truncate(max_results);
        return matches;
    }

    matches.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.rel_path.len().cmp(&b.rel_path.len()))
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });
    matches.truncate(max_results);
    matches
}

fn is_binary_sample(sample: &[u8]) -> bool {
    if sample.contains(&0) {
        return true;
    }
    match std::str::from_utf8(sample) {
        Ok(_) => false,
        // Ignore incomplete multi-byte sequence right at the sample boundary.
        Err(e) => e.error_len().is_some(),
    }
}

/// Search file contents across `files` under `root` for case-insensitive substring `query`.
/// Skips binary/non-UTF-8 files and stops early once `max_results` hits are collected.
pub fn grep_files(root: &str, files: &[String], query: &str, max_results: usize) -> Vec<GrepItem> {
    let q = query.trim();
    if q.is_empty() || max_results == 0 {
        return Vec::new();
    }

    let q_lower = q.to_lowercase();
    let root_path = Path::new(root);
    let mut results = Vec::new();

    'outer: for rel in files {
        let abs = root_path.join(rel);
        let Ok(mut probe) = File::open(&abs) else {
            continue;
        };
        let mut buf = [0u8; 8192];
        let Ok(n) = probe.read(&mut buf) else {
            continue;
        };
        if is_binary_sample(&buf[..n]) {
            continue;
        }

        let Ok(file) = File::open(&abs) else {
            continue;
        };
        let reader = BufReader::new(file);
        for (idx, line_res) in reader.lines().enumerate() {
            let Ok(line_text) = line_res else {
                break; // stop reading non-UTF-8 file
            };
            if let Some(byte_pos) = line_text.to_lowercase().find(&q_lower) {
                results.push(GrepItem {
                    rel_path: rel.clone(),
                    line: idx + 1,
                    col: byte_pos + 1,
                    text: line_text,
                });
                if results.len() >= max_results {
                    break 'outer;
                }
            }
        }
    }

    results
}

/// Read up to `max_lines` lines from `path` for preview rendering.
/// When `skip_binary` is true, inspects the first 8 KiB and returns `PreviewContent::Binary`
/// for NUL-containing or invalid UTF-8 files.
pub fn read_preview_with_options(
    path: &str,
    max_lines: usize,
    skip_binary: bool,
) -> Result<PreviewContent, String> {
    if skip_binary {
        let mut probe =
            File::open(path).map_err(|e| format!("failed to open preview file: {e}"))?;
        let mut buf = [0u8; 8192];
        let n = probe
            .read(&mut buf)
            .map_err(|e| format!("failed to inspect preview file: {e}"))?;
        if is_binary_sample(&buf[..n]) {
            return Ok(PreviewContent::Binary);
        }
    }

    let lines = read_preview(path, max_lines)?;
    Ok(PreviewContent::Text(lines))
}

/// Read up to `max_lines` lines from `path` for preview rendering.
pub fn read_preview(path: &str, max_lines: usize) -> Result<Vec<String>, String> {
    let file = File::open(path).map_err(|e| format!("failed to open preview file: {e}"))?;
    let reader = BufReader::new(file);
    let mut lines = Vec::new();
    for line in reader.lines().take(max_lines) {
        match line {
            Ok(text) => lines.push(text),
            Err(e) => return Err(format!("failed to read preview line: {e}")),
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_dir(label: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("nvim_finder_{label}_{nanos}"));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn plugin_spec_declares_finder_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "finder");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec![
                "files",
                "grep",
                "max_results",
                "preview_lines",
                "show_hidden",
                "skip_binary",
            ]
        );
    }

    #[test]
    fn collect_files_skips_ignored_dirs_and_respects_hidden()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = temp_dir("collect")?;
        fs::create_dir_all(root.join("src/nested"))?;
        fs::create_dir_all(root.join("target/debug"))?;
        fs::create_dir_all(root.join(".git/objects"))?;
        fs::write(root.join("src/nested/main.rs"), "fn main() {}")?;
        fs::write(root.join("target/debug/out"), "")?;
        fs::write(root.join(".git/objects/abc"), "")?;
        fs::write(root.join(".env"), "KEY=VAL")?;

        let root_str = root.to_string_lossy().to_string();
        let hidden_off = collect_files(&root_str, false);
        assert_eq!(hidden_off, vec!["src/nested/main.rs"]);

        let hidden_on = collect_files(&root_str, true);
        assert_eq!(hidden_on, vec![".env", "src/nested/main.rs"]);

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn match_files_prefers_basename_and_consecutive_matches() {
        let files = vec![
            "docs/finder_notes.md".to_string(),
            "crates/finder/src/lib.rs".to_string(),
            "lua/config/finder.lua".to_string(),
            "crates/core/src/settings.rs".to_string(),
        ];

        let results = match_files(&files, "finder.lua", 10);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].rel_path, "lua/config/finder.lua");

        let broad = match_files(&files, "finder", 10);
        assert_eq!(broad.len(), 3);
        assert_eq!(broad[0].rel_path, "lua/config/finder.lua");
        assert!(match_files(&files, "zzz", 10).is_empty());
    }

    #[test]
    fn read_preview_skips_binary_when_enabled() -> Result<(), Box<dyn std::error::Error>> {
        let root = temp_dir("binary")?;
        let bin_path = root.join("data.bin");
        fs::write(&bin_path, b"hello\0world")?;
        let text_path = root.join("note.txt");
        fs::write(&text_path, "hello\nworld\n")?;

        let bin_res = read_preview_with_options(&bin_path.to_string_lossy(), 10, true)?;
        assert_eq!(bin_res, PreviewContent::Binary);

        let text_res = read_preview_with_options(&text_path.to_string_lossy(), 10, true)?;
        assert_eq!(
            text_res,
            PreviewContent::Text(vec!["hello".into(), "world".into()])
        );

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn grep_files_finds_case_insensitive_matches_and_skips_binary()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = temp_dir("grep")?;
        fs::write(root.join("a.txt"), "Hello World\nsecond line\nhello rust\n")?;
        fs::write(root.join("b.bin"), b"hello\0world")?;

        let files = vec!["a.txt".to_string(), "b.bin".to_string()];
        let hits = grep_files(&root.to_string_lossy(), &files, "HELLO", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].rel_path, "a.txt");
        assert_eq!(hits[0].line, 1);
        assert_eq!(hits[0].col, 1);
        assert_eq!(hits[1].line, 3);

        let capped = grep_files(&root.to_string_lossy(), &files, "hello", 1);
        assert_eq!(capped.len(), 1);

        assert!(grep_files(&root.to_string_lossy(), &files, "   ", 10).is_empty());

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
