//! Pure Rust TODO comment scanner (zero `mlua`).

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Category of a TODO-style comment marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoKind {
    Fix,
    Todo,
    Hack,
    Note,
    Perf,
}

impl TodoKind {
    pub const fn hl_group(self) -> &'static str {
        match self {
            Self::Fix => "NvimCoreTodoFix",
            Self::Todo => "NvimCoreTodoTodo",
            Self::Hack => "NvimCoreTodoHack",
            Self::Note => "NvimCoreTodoNote",
            Self::Perf => "NvimCoreTodoPerf",
        }
    }

    pub const fn badge(self) -> &'static str {
        match self {
            Self::Fix => "FIX ",
            Self::Todo => "TODO",
            Self::Hack => "HACK",
            Self::Note => "NOTE",
            Self::Perf => "PERF",
        }
    }
}

/// A single keyword match within a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoMatch {
    pub kind: TodoKind,
    pub keyword: String,
    pub col_start: usize,
    pub col_end: usize,
    pub text: String,
}

/// A single TODO occurrence found inside a workspace file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    pub path: PathBuf,
    pub rel_path: String,
    pub line: usize,
    pub col: usize,
    pub kind: TodoKind,
    pub keyword: String,
    pub text: String,
}

const KEYWORDS: &[(&str, TodoKind)] = &[
    ("FIXME", TodoKind::Fix),
    ("FIX", TodoKind::Fix),
    ("BUG", TodoKind::Fix),
    ("TODO", TodoKind::Todo),
    ("HACK", TodoKind::Hack),
    ("WARNING", TodoKind::Hack),
    ("WARN", TodoKind::Hack),
    ("NOTE", TodoKind::Note),
    ("PERF", TodoKind::Perf),
];

const IGNORED_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "build",
    ".next",
    ".cache",
];

const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_RESULTS: usize = 500;

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Scan a single line for `KEYWORD:` or `KEYWORD(author):` markers.
pub fn scan_line(line: &str) -> Vec<TodoMatch> {
    let bytes = line.as_bytes();
    let mut matches = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let prev_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
        if !prev_ok {
            i += 1;
            continue;
        }

        let mut matched: Option<(&str, TodoKind, usize)> = None;
        for &(kw, kind) in KEYWORDS {
            if bytes[i..].starts_with(kw.as_bytes()) {
                let mut end = i + kw.len();
                // Allow optional `(author)` immediately after keyword.
                if end < bytes.len() && bytes[end] == b'(' {
                    if let Some(rel_close) = bytes[end + 1..].iter().position(|&b| b == b')') {
                        end = end + 1 + rel_close + 1;
                    }
                }
                if end < bytes.len() && bytes[end] == b':' {
                    matched = Some((kw, kind, end + 1));
                    break;
                }
            }
        }

        if let Some((kw, kind, col_end)) = matched {
            let text = line[col_end..].trim().to_string();
            matches.push(TodoMatch {
                kind,
                keyword: kw.to_string(),
                col_start: i,
                col_end,
                text,
            });
            i = col_end;
        } else {
            i += 1;
        }
    }

    matches
}

/// Scan files under `root` iteratively using an explicit stack (no recursion).
pub fn scan_workspace(root: &Path, max_files: usize) -> Vec<TodoItem> {
    let mut results = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut scanned_files = 0usize;

    while let Some(dir) = stack.pop() {
        if scanned_files >= max_files || results.len() >= MAX_RESULTS {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };

        let mut subdirs = Vec::new();
        let mut files = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                if name_str.starts_with('.') || IGNORED_DIRS.contains(&name_str.as_ref()) {
                    continue;
                }
                subdirs.push(path);
            } else if ft.is_file() {
                files.push(path);
            }
        }

        subdirs.sort();
        files.sort();
        for sd in subdirs.into_iter().rev() {
            stack.push(sd);
        }

        for file_path in files {
            if scanned_files >= max_files || results.len() >= MAX_RESULTS {
                break;
            }
            let Ok(meta) = fs::metadata(&file_path) else {
                continue;
            };
            if meta.len() > MAX_FILE_BYTES {
                continue;
            }
            let Ok(bytes) = fs::read(&file_path) else {
                continue;
            };
            // Skip likely binary files.
            if bytes.iter().take(1024).any(|&b| b == 0) {
                continue;
            }
            let Ok(content) = String::from_utf8(bytes) else {
                continue;
            };
            scanned_files += 1;

            let rel_path = file_path
                .strip_prefix(root)
                .unwrap_or(&file_path)
                .to_string_lossy()
                .replace('\\', "/");

            for (idx, line) in content.lines().enumerate() {
                for m in scan_line(line) {
                    if results.len() >= MAX_RESULTS {
                        break;
                    }
                    results.push(TodoItem {
                        path: file_path.clone(),
                        rel_path: rel_path.clone(),
                        line: idx + 1,
                        col: m.col_start,
                        kind: m.kind,
                        keyword: m.keyword,
                        text: m.text,
                    });
                }
            }
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_keywords_and_respects_boundaries() {
        let hits = scan_line("// TODO: implement cache and FIXME(alice): race condition");
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].kind, TodoKind::Todo);
        assert_eq!(hits[0].keyword, "TODO");
        assert_eq!(hits[0].col_start, 3);
        assert_eq!(hits[1].kind, TodoKind::Fix);
        assert_eq!(hits[1].keyword, "FIXME");
        assert!(hits[1].text.contains("race condition"));

        assert!(scan_line("let MY_TODO: i32 = 1;").is_empty());
        assert!(scan_line("let todo = 1;").is_empty());
    }

    #[test]
    fn scans_workspace_iteratively() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("nvim_todo_test_{}", std::process::id()));
        let sub = dir.join("src");
        let ignored = dir.join("target");
        fs::create_dir_all(&sub)?;
        fs::create_dir_all(&ignored)?;
        fs::write(sub.join("main.rs"), "// NOTE: hello world\n")?;
        fs::write(ignored.join("skip.rs"), "// TODO: must be ignored\n")?;

        let items = scan_workspace(&dir, 100);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, TodoKind::Note);
        assert_eq!(items[0].rel_path, "src/main.rs");
        assert_eq!(items[0].line, 1);
        Ok(())
    }
}
