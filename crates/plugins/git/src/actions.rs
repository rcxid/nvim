//! Pure hunk patch builder, reset range calculator, and `git apply --cached` helpers (zero `mlua`).

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{core::find_repo_root, diff::Hunk};

/// Resolved repository root and normalized repo-relative POSIX path for a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoFile {
    pub repo_root: PathBuf,
    pub rel_path: String,
}

/// 0-based half-open buffer line range `[start_row0, end_row0)` replacement for resetting a hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetRange {
    pub start_row0: i64,
    pub end_row0: i64,
    pub lines: Vec<String>,
}

/// Resolve the Git repository root and repo-relative path for `file_path`.
pub fn resolve_repo_file(file_path: &Path) -> Option<RepoFile> {
    let parent = file_path.parent()?;
    let repo_root = find_repo_root(parent.to_str()?)?;
    let canon_root = fs::canonicalize(&repo_root).unwrap_or_else(|_| repo_root.clone());
    let canon_file = fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
    let rel = canon_file.strip_prefix(&canon_root).ok()?;
    Some(RepoFile {
        repo_root,
        rel_path: rel.to_string_lossy().replace('\\', "/"),
    })
}

/// Find the hunk containing 1-based cursor line `line`.
pub fn hunk_at_line(hunks: &[Hunk], line: usize) -> Option<&Hunk> {
    hunks.iter().find(|h| {
        if h.new_count == 0 {
            line == h.anchor_line()
        } else {
            let start = h.new_start.max(1);
            let end = start + h.new_count - 1;
            line >= start && line <= end
        }
    })
}

/// Build a valid unified-zero patch for staging or unstaging a single [`Hunk`].
pub fn build_hunk_patch(rel_path: &str, hunk: &Hunk) -> String {
    let mut out = String::new();
    out.push_str(&format!("diff --git a/{rel_path} b/{rel_path}\n"));
    out.push_str(&format!("--- a/{rel_path}\n"));
    out.push_str(&format!("+++ b/{rel_path}\n"));
    out.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        hunk.old_start, hunk.old_count, hunk.new_start, hunk.new_count
    ));
    for line in &hunk.removed {
        out.push('-');
        out.push_str(line);
        out.push('\n');
    }
    for line in &hunk.added {
        out.push('+');
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Compute the 0-based buffer replacement range that restores `hunk` to its `HEAD` content.
pub fn compute_reset_range(hunk: &Hunk, total_lines: usize) -> ResetRange {
    let max_len = i64::try_from(total_lines).unwrap_or(i64::MAX);
    if hunk.new_count == 0 {
        let insert_at = if hunk.new_start == 0 {
            0
        } else {
            i64::try_from(hunk.new_start).unwrap_or(0).clamp(0, max_len)
        };
        return ResetRange {
            start_row0: insert_at,
            end_row0: insert_at,
            lines: hunk.removed.clone(),
        };
    }

    let start0 = i64::try_from(hunk.new_start.saturating_sub(1))
        .unwrap_or(0)
        .clamp(0, max_len);
    let count = i64::try_from(hunk.new_count).unwrap_or(0);
    let end0 = start0.saturating_add(count).clamp(start0, max_len);
    ResetRange {
        start_row0: start0,
        end_row0: end0,
        lines: hunk.removed.clone(),
    }
}

/// Apply a unified-zero patch to the Git index (`--cached`), optionally reversed to unstage.
pub fn apply_patch_cached(repo_root: &Path, patch: &str, reverse: bool) -> Result<(), String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo_root).args([
        "apply",
        "--cached",
        "--unidiff-zero",
        "--whitespace=nowarn",
    ]);
    if reverse {
        cmd.arg("--reverse");
    }
    cmd.arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn git apply: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(patch.as_bytes())
            .map_err(|e| format!("failed to write patch to git apply: {e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("failed to wait for git apply: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err("git apply failed".into())
        } else {
            Err(stderr)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::HunkKind;

    #[test]
    fn builds_valid_unified_zero_patch() {
        let hunk = Hunk {
            kind: HunkKind::Change,
            old_start: 10,
            old_count: 1,
            new_start: 10,
            new_count: 2,
            removed: vec!["old line".into()],
            added: vec!["new 1".into(), "new 2".into()],
        };
        let patch = build_hunk_patch("src/main.rs", &hunk);
        assert!(patch.starts_with("diff --git a/src/main.rs b/src/main.rs\n"));
        assert!(patch.contains("@@ -10,1 +10,2 @@\n"));
        assert!(patch.contains("-old line\n+new 1\n+new 2\n"));
    }

    #[test]
    fn hunk_at_line_and_reset_range_handle_add_change_and_delete() {
        let add = Hunk {
            kind: HunkKind::Add,
            old_start: 2,
            old_count: 0,
            new_start: 3,
            new_count: 2,
            removed: vec![],
            added: vec!["a".into(), "b".into()],
        };
        let del = Hunk {
            kind: HunkKind::Delete,
            old_start: 8,
            old_count: 1,
            new_start: 9,
            new_count: 0,
            removed: vec!["gone".into()],
            added: vec![],
        };
        let hunks = vec![add.clone(), del.clone()];
        assert_eq!(hunk_at_line(&hunks, 3), Some(&add));
        assert_eq!(hunk_at_line(&hunks, 4), Some(&add));
        assert_eq!(hunk_at_line(&hunks, 5), None);
        assert_eq!(hunk_at_line(&hunks, 9), Some(&del));

        assert_eq!(
            compute_reset_range(&add, 20),
            ResetRange {
                start_row0: 2,
                end_row0: 4,
                lines: vec![],
            }
        );
        assert_eq!(
            compute_reset_range(&del, 20),
            ResetRange {
                start_row0: 9,
                end_row0: 9,
                lines: vec!["gone".into()],
            }
        );
    }
}
