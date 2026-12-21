//! Lightweight Git status parser using `git status --porcelain=v1 -z`.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
};

/// Normalized single-character Git status for files and propagated directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitStatus {
    Added,
    Untracked,
    Deleted,
    Modified,
    Conflict,
}

impl GitStatus {
    /// Short badge code exposed to Lua UI renderers.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Added => "A",
            Self::Untracked => "?",
            Self::Deleted => "D",
            Self::Modified => "M",
            Self::Conflict => "U",
        }
    }

    fn merge(self, other: Self) -> Self {
        use GitStatus::*;
        match (self, other) {
            (Conflict, _) | (_, Conflict) => Conflict,
            (a, b) if a == b => a,
            (Added, Untracked) | (Untracked, Added) => Untracked,
            // Any mix involving Modified, or additions mixed with deletions, becomes Modified.
            _ => Modified,
        }
    }
}

fn classify_xy(x: char, y: char) -> Option<GitStatus> {
    if x == '?' && y == '?' {
        return Some(GitStatus::Untracked);
    }
    if x == 'U' || y == 'U' || (x == 'A' && y == 'A') || (x == 'D' && y == 'D') {
        return Some(GitStatus::Conflict);
    }
    if x == 'M' || y == 'M' || x == 'R' || y == 'R' || x == 'C' || y == 'C' {
        return Some(GitStatus::Modified);
    }
    if x == 'D' || y == 'D' {
        return Some(GitStatus::Deleted);
    }
    if x == 'A' || y == 'A' {
        return Some(GitStatus::Added);
    }
    None
}

fn update_status(map: &mut HashMap<String, GitStatus>, key: String, status: GitStatus) {
    map.entry(key)
        .and_modify(|existing| *existing = existing.merge(status))
        .or_insert(status);
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Parse NUL-separated `git status --porcelain=v1 -z` output relative to `repo_root`,
/// propagating file statuses upward to ancestor directories up to `repo_root`.
pub fn parse_porcelain_z(repo_root: &Path, raw: &str) -> HashMap<String, GitStatus> {
    let mut map: HashMap<String, GitStatus> = HashMap::new();
    let root_norm = normalize_path(repo_root);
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

        let rel_path = &record[3..];
        // For rename/copy entries in -z mode, the following record is the original path.
        if x == 'R' || x == 'C' {
            let _ = records.next();
        }

        let Some(status) = classify_xy(x, y) else {
            continue;
        };

        let full_path: PathBuf = repo_root.join(rel_path);
        update_status(&mut map, normalize_path(&full_path), status);

        // Propagate upward to every parent directory up to and including `repo_root`.
        let mut parent = full_path.parent();
        while let Some(dir) = parent {
            let dir_norm = normalize_path(dir);
            if dir_norm.is_empty() {
                break;
            }
            update_status(&mut map, dir_norm.clone(), status);
            if dir_norm == root_norm {
                break;
            }
            parent = dir.parent();
        }
    }

    map
}

fn find_repo_root(dir: &str) -> Option<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let root = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if root.is_empty() {
        None
    } else {
        Some(PathBuf::from(root))
    }
}

/// Return a map from normalized absolute path -> `GitStatus` for the repository containing `dir`.
/// Returns an empty map if `dir` is not inside a Git repository or `git` fails.
pub fn repo_status(dir: &str) -> HashMap<String, GitStatus> {
    let Some(repo_root) = find_repo_root(dir) else {
        return HashMap::new();
    };
    let Ok(output) = Command::new("git")
        .arg("-C")
        .arg(&repo_root)
        .args(["status", "--porcelain=v1", "-z", "--untracked-files=all"])
        .output()
    else {
        return HashMap::new();
    };
    if !output.status.success() {
        return HashMap::new();
    }
    let raw = String::from_utf8_lossy(&output.stdout);
    parse_porcelain_z(&repo_root, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_statuses_renames_and_propagates_to_parents() {
        let root = Path::new("/repo");
        let raw = concat!(
            " M crates/tree/src/lib.rs\0",
            "?? crates/git/Cargo.toml\0",
            "R  new_name.rs\0old_name.rs\0",
            " D deleted.rs\0",
            "UU conflict.rs\0",
            "A  added.rs\0",
        );

        let map = parse_porcelain_z(root, raw);
        assert_eq!(
            map.get("/repo/crates/tree/src/lib.rs"),
            Some(&GitStatus::Modified)
        );
        assert_eq!(map.get("/repo/crates/tree/src"), Some(&GitStatus::Modified));
        assert_eq!(map.get("/repo/crates/tree"), Some(&GitStatus::Modified));
        // `crates` contains both Modified and Untracked -> Modified wins
        assert_eq!(map.get("/repo/crates"), Some(&GitStatus::Modified));
        assert_eq!(
            map.get("/repo/crates/git/Cargo.toml"),
            Some(&GitStatus::Untracked)
        );
        assert_eq!(map.get("/repo/crates/git"), Some(&GitStatus::Untracked));
        assert_eq!(map.get("/repo/new_name.rs"), Some(&GitStatus::Modified));
        assert_eq!(map.get("/repo/old_name.rs"), None);
        assert_eq!(map.get("/repo/deleted.rs"), Some(&GitStatus::Deleted));
        assert_eq!(map.get("/repo/conflict.rs"), Some(&GitStatus::Conflict));
        assert_eq!(map.get("/repo/added.rs"), Some(&GitStatus::Added));
        // `repo` root contains Conflict -> Conflict wins
        assert_eq!(map.get("/repo"), Some(&GitStatus::Conflict));
    }

    #[test]
    fn directory_merge_rules_cover_mixed_states() {
        let root = Path::new("/repo");

        // Only additions (A + ??) -> green (Untracked/Added)
        let adds = parse_porcelain_z(root, "A  dir/a.rs\0?? dir/b.rs\0");
        assert_eq!(adds.get("/repo/dir"), Some(&GitStatus::Untracked));
        assert_eq!(adds.get("/repo"), Some(&GitStatus::Untracked));

        // Only deletions -> red (Deleted)
        let dels = parse_porcelain_z(root, " D dir/a.rs\0");
        assert_eq!(dels.get("/repo/dir"), Some(&GitStatus::Deleted));
        assert_eq!(dels.get("/repo"), Some(&GitStatus::Deleted));

        // Add + Delete -> yellow (Modified)
        let add_del = parse_porcelain_z(root, "A  dir/a.rs\0 D dir/b.rs\0");
        assert_eq!(add_del.get("/repo/dir"), Some(&GitStatus::Modified));
        assert_eq!(add_del.get("/repo"), Some(&GitStatus::Modified));

        // Add + Delete + Modify -> yellow (Modified)
        let all_mix = parse_porcelain_z(root, "A  dir/a.rs\0 D dir/b.rs\0 M dir/c.rs\0");
        assert_eq!(all_mix.get("/repo/dir"), Some(&GitStatus::Modified));
        assert_eq!(all_mix.get("/repo"), Some(&GitStatus::Modified));
    }

    #[test]
    fn non_repo_returns_empty_map() {
        let map = repo_status("/tmp");
        assert!(map.is_empty());
    }
}
