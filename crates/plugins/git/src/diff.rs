//! Pure unified-zero Git diff parser and in-memory buffer diff helper (zero `mlua` dependency).

use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

use crate::core::find_repo_root;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Classification of a single git diff hunk for signcolumn rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HunkKind {
    Add,
    Change,
    Delete,
    TopDelete,
    ChangeDelete,
}

/// Single signcolumn marker position (1-based line number).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignMark {
    pub line: usize,
    pub kind: HunkKind,
}

/// Parsed `-U0` diff hunk relative to the working buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    pub kind: HunkKind,
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub removed: Vec<String>,
    pub added: Vec<String>,
}

impl Hunk {
    /// Primary 1-based cursor target line when jumping to this hunk.
    pub fn anchor_line(&self) -> usize {
        self.new_start.max(1)
    }

    /// Expand this hunk into individual 1-based signcolumn marks.
    pub fn sign_marks(&self) -> Vec<SignMark> {
        match self.kind {
            HunkKind::TopDelete => vec![SignMark {
                line: 1,
                kind: HunkKind::TopDelete,
            }],
            HunkKind::Delete => vec![SignMark {
                line: self.new_start.max(1),
                kind: HunkKind::Delete,
            }],
            HunkKind::Add | HunkKind::Change => (0..self.new_count)
                .map(|offset| SignMark {
                    line: self.new_start + offset,
                    kind: self.kind,
                })
                .collect(),
            HunkKind::ChangeDelete => (0..self.new_count)
                .map(|offset| {
                    let kind = if offset + 1 == self.new_count {
                        HunkKind::ChangeDelete
                    } else {
                        HunkKind::Change
                    };
                    SignMark {
                        line: self.new_start + offset,
                        kind,
                    }
                })
                .collect(),
        }
    }
}

struct RangeSpec {
    start: usize,
    count: usize,
}

fn parse_range(token: &str) -> Option<RangeSpec> {
    let body = token
        .strip_prefix('-')
        .or_else(|| token.strip_prefix('+'))?;
    match body.split_once(',') {
        Some((s, c)) => Some(RangeSpec {
            start: s.parse().ok()?,
            count: c.parse().ok()?,
        }),
        None => Some(RangeSpec {
            start: body.parse().ok()?,
            count: 1,
        }),
    }
}

struct HunkHeader {
    old: RangeSpec,
    new: RangeSpec,
}

fn parse_header(line: &str) -> Option<HunkHeader> {
    let rest = line.strip_prefix("@@ ")?;
    let end = rest.find(" @@")?;
    let mut parts = rest[..end].split_whitespace();
    let old = parse_range(parts.next()?)?;
    let new = parse_range(parts.next()?)?;
    Some(HunkHeader { old, new })
}

fn classify_hunk(old_count: usize, new_start: usize, new_count: usize) -> HunkKind {
    if old_count == 0 {
        HunkKind::Add
    } else if new_count == 0 {
        if new_start == 0 {
            HunkKind::TopDelete
        } else {
            HunkKind::Delete
        }
    } else if new_count < old_count {
        HunkKind::ChangeDelete
    } else {
        HunkKind::Change
    }
}

/// Parse `git diff -U0` output into a list of [`Hunk`] records.
pub fn parse_unified_zero(diff_text: &str) -> Vec<Hunk> {
    let mut hunks = Vec::new();
    let mut current: Option<Hunk> = None;

    for line in diff_text.lines() {
        if line.starts_with("@@ ") {
            if let Some(hunk) = current.take() {
                hunks.push(hunk);
            }
            if let Some(hdr) = parse_header(line) {
                let kind = classify_hunk(hdr.old.count, hdr.new.start, hdr.new.count);
                current = Some(Hunk {
                    kind,
                    old_start: hdr.old.start,
                    old_count: hdr.old.count,
                    new_start: hdr.new.start,
                    new_count: hdr.new.count,
                    removed: Vec::new(),
                    added: Vec::new(),
                });
            }
            continue;
        }
        if line.starts_with("diff --git ")
            || line.starts_with("index ")
            || line.starts_with("--- ")
            || line.starts_with("+++ ")
            || line.starts_with("\\ No newline")
        {
            continue;
        }
        if let Some(hunk) = current.as_mut() {
            if let Some(rest) = line.strip_prefix('-') {
                hunk.removed.push(rest.to_string());
            } else if let Some(rest) = line.strip_prefix('+') {
                hunk.added.push(rest.to_string());
            }
        }
    }

    if let Some(hunk) = current {
        hunks.push(hunk);
    }
    hunks
}

fn next_temp_path(label: &str) -> std::path::PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    std::env::temp_dir().join(format!("nvim_core_git_{label}_{pid}_{seq}"))
}

fn git_show_head(repo_root: &Path, rel_path: &str) -> Option<Vec<u8>> {
    let spec = format!("HEAD:{rel_path}");
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["show", &spec])
        .output()
        .ok()?;
    output.status.success().then_some(output.stdout)
}

fn is_tracked(repo_root: &Path, rel_path: &str) -> bool {
    Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["ls-files", "--error-unmatch", "--", rel_path])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Diff in-memory `buffer_lines` for `file_path` against `HEAD`.
/// Returns `None` if `file_path` is not inside a Git repository.
pub fn diff_buffer_against_head(file_path: &Path, buffer_lines: &[String]) -> Option<Vec<Hunk>> {
    let parent = file_path.parent()?;
    let repo_root = find_repo_root(parent.to_str()?)?;
    let canon_root = fs::canonicalize(&repo_root).unwrap_or(repo_root.clone());
    let canon_file = fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
    let rel = canon_file.strip_prefix(&canon_root).ok()?;
    let rel_str = rel.to_string_lossy().replace('\\', "/");

    let head_bytes = match git_show_head(&repo_root, &rel_str) {
        Some(bytes) => bytes,
        None => {
            if is_tracked(&repo_root, &rel_str) || buffer_lines.is_empty() {
                return Some(Vec::new());
            }
            // Untracked new file: mark all lines as added.
            return Some(vec![Hunk {
                kind: HunkKind::Add,
                old_start: 0,
                old_count: 0,
                new_start: 1,
                new_count: buffer_lines.len(),
                removed: Vec::new(),
                added: buffer_lines.to_vec(),
            }]);
        }
    };

    let tmp_head = next_temp_path("head");
    if fs::write(&tmp_head, &head_bytes).is_err() {
        return Some(Vec::new());
    }

    let mut buf_text = buffer_lines.join("\n");
    if head_bytes.ends_with(b"\n") && !buf_text.is_empty() {
        buf_text.push('\n');
    }

    let mut child = match Command::new("git")
        .args([
            "diff",
            "--no-index",
            "--no-color",
            "--no-ext-diff",
            "-U0",
            "--",
        ])
        .arg(&tmp_head)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => {
            let _ = fs::remove_file(&tmp_head);
            return Some(Vec::new());
        }
    };

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(buf_text.as_bytes());
    }
    let output = child.wait_with_output();
    let _ = fs::remove_file(&tmp_head);

    let Ok(out) = output else {
        return Some(Vec::new());
    };
    // `git diff --no-index` exits 0 (no diff) or 1 (diff found).
    if out.status.code() != Some(0) && out.status.code() != Some(1) {
        return Some(Vec::new());
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    Some(parse_unified_zero(&raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_add_change_delete_and_top_delete_hunks() {
        let diff = concat!(
            "diff --git a/f.rs b/f.rs\n",
            "index 1111111..2222222 100644\n",
            "--- a/f.rs\n",
            "+++ b/f.rs\n",
            "@@ -1 +0,0 @@\n",
            "-top line\n",
            "@@ -4,0 +4,2 @@\n",
            "+added 1\n",
            "+added 2\n",
            "@@ -10,2 +12 @@\n",
            "-old a\n",
            "-old b\n",
            "+new a\n",
            "@@ -20 +21,0 @@\n",
            "-gone\n",
            "@@ -30 +30 @@\n",
            "-before\n",
            "+after\n",
        );

        let hunks = parse_unified_zero(diff);
        assert_eq!(hunks.len(), 5);

        assert_eq!(hunks[0].kind, HunkKind::TopDelete);
        assert_eq!(hunks[0].anchor_line(), 1);
        assert_eq!(hunks[0].removed, vec!["top line"]);
        assert_eq!(
            hunks[0].sign_marks(),
            vec![SignMark {
                line: 1,
                kind: HunkKind::TopDelete
            }]
        );

        assert_eq!(hunks[1].kind, HunkKind::Add);
        assert_eq!(hunks[1].sign_marks().len(), 2);
        assert_eq!(hunks[1].added, vec!["added 1", "added 2"]);

        assert_eq!(hunks[2].kind, HunkKind::ChangeDelete);
        assert_eq!(hunks[2].anchor_line(), 12);
        assert_eq!(
            hunks[2].sign_marks(),
            vec![SignMark {
                line: 12,
                kind: HunkKind::ChangeDelete
            }]
        );

        assert_eq!(hunks[3].kind, HunkKind::Delete);
        assert_eq!(hunks[3].anchor_line(), 21);

        assert_eq!(hunks[4].kind, HunkKind::Change);
        assert_eq!(hunks[4].anchor_line(), 30);
    }
}
