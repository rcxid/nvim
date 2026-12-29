//! Pure Rust parsers, pagination, and CLI wrappers for Git status/branches/log panels (zero `mlua`).

use std::{path::Path, process::Command};

pub const PANEL_PAGE_SIZE: usize = 10;

/// Half-open item range `[start, end)` for a clamped 0-based page index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRange {
    pub page: usize,
    pub total_pages: usize,
    pub start: usize,
    pub end: usize,
}

/// Paginated cursor position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorPosPage {
    pub page: usize,
    pub cursor: usize,
}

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

pub fn clamp_cursor(cursor: usize, page_len: usize) -> usize {
    if page_len == 0 {
        0
    } else {
        cursor.min(page_len - 1)
    }
}

pub fn step_selection(
    total: usize,
    page: usize,
    cursor: usize,
    page_size: usize,
    delta: isize,
) -> CursorPosPage {
    if total == 0 {
        return CursorPosPage { page: 0, cursor: 0 };
    }
    let size = page_size.max(1);
    let range = paginate(total, page, size);
    let page_len = range.end.saturating_sub(range.start);
    let cur = clamp_cursor(cursor, page_len);
    let global = (range.start + cur).min(total - 1);
    let step = delta.unsigned_abs() % total;
    let next_global = if delta >= 0 {
        (global + step) % total
    } else {
        (global + total - step) % total
    };
    CursorPosPage {
        page: next_global / size,
        cursor: next_global % size,
    }
}

pub fn truncate_ellipsis(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars {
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

/// Grouping order for `:NvimCoreGitStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StatusSection {
    Conflict,
    Staged,
    Unstaged,
    Untracked,
}

impl StatusSection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Conflict => "CONFLICT",
            Self::Staged => "STAGED  ",
            Self::Unstaged => "UNSTAGED",
            Self::Untracked => "UNTRACK ",
        }
    }

    pub fn hl(self) -> &'static str {
        match self {
            Self::Conflict => "DiagnosticError",
            Self::Staged => "DiagnosticOk",
            Self::Unstaged => "DiagnosticWarn",
            Self::Untracked => "Comment",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    pub section: StatusSection,
    pub code: String,
    pub rel_path: String,
}

/// Parse `git status --porcelain=v1 -z --untracked-files=all` into grouped status rows.
pub fn parse_status_entries(raw: &str) -> Vec<StatusEntry> {
    let mut list = Vec::new();
    let mut records = raw.split('\0');

    while let Some(record) = records.next() {
        if record.len() < 4 {
            continue;
        }
        let mut chars = record.chars();
        let Some(x) = chars.next() else {
            continue;
        };
        let Some(y) = chars.next() else {
            continue;
        };
        let Some(space) = chars.next() else {
            continue;
        };
        if space != ' ' {
            continue;
        }
        let rel_path = record[3..].to_string();
        if x == 'R' || x == 'C' {
            let _ = records.next();
        }
        if x == '?' && y == '?' {
            list.push(StatusEntry {
                section: StatusSection::Untracked,
                code: "??".into(),
                rel_path,
            });
            continue;
        }
        if x == 'U' || y == 'U' || (x == 'A' && y == 'A') || (x == 'D' && y == 'D') {
            list.push(StatusEntry {
                section: StatusSection::Conflict,
                code: format!("{x}{y}"),
                rel_path,
            });
            continue;
        }
        if x != ' ' {
            list.push(StatusEntry {
                section: StatusSection::Staged,
                code: format!("{x} "),
                rel_path: rel_path.clone(),
            });
        }
        if y != ' ' {
            list.push(StatusEntry {
                section: StatusSection::Unstaged,
                code: format!(" {y}"),
                rel_path,
            });
        }
    }

    list.sort_by(|a, b| {
        a.section
            .cmp(&b.section)
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });
    list
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchEntry {
    pub name: String,
    pub is_current: bool,
}

/// Parse `git branch --format=%(HEAD)%09%(refname:short)` output.
pub fn parse_branches(raw: &str) -> Vec<BranchEntry> {
    let mut branches = Vec::new();
    for line in raw.lines() {
        let Some((head, name)) = line.split_once('\t') else {
            continue;
        };
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            branches.push(BranchEntry {
                name: trimmed.to_string(),
                is_current: head.trim() == "*",
            });
        }
    }
    branches.sort_by(|a, b| {
        b.is_current
            .cmp(&a.is_current)
            .then_with(|| a.name.cmp(&b.name))
    });
    branches
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub sha: String,
    pub author: String,
    pub time: u64,
    pub summary: String,
}

/// Parse `git log --format=%h%x1f%an%x1f%at%x1f%s` output.
pub fn parse_git_log(raw: &str) -> Vec<LogEntry> {
    let mut entries = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split('\x1f').collect();
        if parts.len() < 4 {
            continue;
        }
        let sha = parts[0].trim();
        if sha.is_empty() {
            continue;
        }
        entries.push(LogEntry {
            sha: sha.to_string(),
            author: parts[1].trim().to_string(),
            time: parts[2].trim().parse::<u64>().unwrap_or(0),
            summary: parts[3].trim().to_string(),
        });
    }
    entries
}

pub fn fetch_status(repo_root: &Path) -> Vec<StatusEntry> {
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["status", "--porcelain=v1", "-z", "--untracked-files=all"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_status_entries(&String::from_utf8_lossy(&out.stdout))
}

fn run_git_checked(repo_root: &Path, args: &[&str]) -> Result<(), String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run git: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "git command failed".into()
        } else {
            err
        })
    }
}

pub fn stage_file(repo_root: &Path, rel_path: &str) -> Result<(), String> {
    run_git_checked(repo_root, &["add", "--", rel_path])
}

pub fn unstage_file(repo_root: &Path, rel_path: &str) -> Result<(), String> {
    run_git_checked(repo_root, &["restore", "--staged", "--", rel_path])
}

pub fn restore_file(repo_root: &Path, rel_path: &str) -> Result<(), String> {
    run_git_checked(repo_root, &["restore", "--", rel_path])
}

pub fn fetch_branches(repo_root: &Path) -> Vec<BranchEntry> {
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["branch", "--format=%(HEAD)%09%(refname:short)"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_branches(&String::from_utf8_lossy(&out.stdout))
}

pub fn checkout_branch(repo_root: &Path, branch: &str) -> Result<(), String> {
    run_git_checked(repo_root, &["switch", branch])
}

pub fn fetch_log(repo_root: &Path, limit: usize) -> Vec<LogEntry> {
    let n = format!("-n{}", limit.max(1));
    let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["log", &n, "--format=%h%x1f%an%x1f%at%x1f%s"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    parse_git_log(&String::from_utf8_lossy(&out.stdout))
}

pub fn fetch_commit_stat(repo_root: &Path, sha: &str) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["show", "--stat", "--no-color", sha])
        .output()
        .map_err(|e| format!("failed to run git show: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_entries_grouped_by_section() {
        let raw = "MM both.rs\0A  staged.rs\0 M unstaged.rs\0?? new.rs\0UU clash.rs\0";
        let entries = parse_status_entries(raw);
        assert_eq!(entries.len(), 6);
        assert_eq!(entries[0].section, StatusSection::Conflict);
        assert_eq!(entries[0].rel_path, "clash.rs");
        assert_eq!(entries[1].section, StatusSection::Staged);
        assert_eq!(entries[1].rel_path, "both.rs");
        assert_eq!(entries[2].rel_path, "staged.rs");
        assert_eq!(entries[3].section, StatusSection::Unstaged);
        assert_eq!(entries[5].section, StatusSection::Untracked);
    }

    #[test]
    fn parses_branches_and_log_entries() {
        let br = " \tfeat/a\n*\tmain\n";
        let branches = parse_branches(br);
        assert_eq!(branches[0].name, "main");
        assert!(branches[0].is_current);
        assert_eq!(branches[1].name, "feat/a");

        let log = "abc1234\x1fAlice\x1f1700000000\x1ffeat(git): add panels\n";
        let entries = parse_git_log(log);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].sha, "abc1234");
        assert_eq!(entries[0].author, "Alice");
    }

    #[test]
    fn step_selection_wraps_across_pages() {
        let next = step_selection(25, 0, 9, 10, 1);
        assert_eq!(next, CursorPosPage { page: 1, cursor: 0 });
        let prev = step_selection(25, 1, 0, 10, -1);
        assert_eq!(prev, CursorPosPage { page: 0, cursor: 9 });
        let wrap_top = step_selection(25, 0, 0, 10, -1);
        assert_eq!(wrap_top, CursorPosPage { page: 2, cursor: 4 });
    }
}
