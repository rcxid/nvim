//! Pure project file tree scanner (zero `mlua` dependency).

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, bail};

/// A flattened node in the rendered project tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
}

fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.')
}

fn read_sorted_nodes(
    dir: &Path,
    depth: usize,
    expanded_dirs: &HashSet<String>,
    show_hidden: bool,
) -> Vec<TreeNode> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut entries: Vec<(String, String, bool)> = Vec::new();
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !show_hidden && is_hidden_name(&name) {
            continue;
        }
        let path = entry.path();
        let path_str = path.to_string_lossy().to_string();
        let is_dir = entry
            .file_type()
            .map(|ft| ft.is_dir())
            .unwrap_or_else(|_| path.is_dir());
        entries.push((path_str, name, is_dir));
    }

    // Directories first, then files; case-insensitive alphabetical order.
    entries.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
            .then_with(|| a.1.cmp(&b.1))
    });

    entries
        .into_iter()
        .map(|(path, name, is_dir)| {
            let expanded = is_dir && expanded_dirs.contains(&path);
            TreeNode {
                path,
                name,
                depth,
                is_dir,
                expanded,
            }
        })
        .collect()
}

/// Build a flattened list of visible tree nodes starting at `root` using iterative DFS.
pub fn build_tree(root: &str, expanded_dirs: &[String], show_hidden: bool) -> Vec<TreeNode> {
    let expanded_set: HashSet<String> = expanded_dirs.iter().cloned().collect();
    let mut visited: HashSet<String> = HashSet::new();
    let mut nodes = Vec::new();

    // Explicit stack pushed in reverse order to preserve pre-order traversal.
    let mut stack: Vec<TreeNode> =
        read_sorted_nodes(Path::new(root), 0, &expanded_set, show_hidden)
            .into_iter()
            .rev()
            .collect();

    while let Some(node) = stack.pop() {
        if node.expanded && visited.insert(node.path.clone()) {
            let children = read_sorted_nodes(
                Path::new(&node.path),
                node.depth + 1,
                &expanded_set,
                show_hidden,
            );
            stack.extend(children.into_iter().rev());
        }
        nodes.push(node);
    }

    nodes
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn make_temp_dir(label: &str) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("nvim_tree_{label}_{nanos}"));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn build_tree_sorts_dirs_first_and_respects_hidden_and_expanded()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = make_temp_dir("sort")?;
        fs::create_dir_all(root.join("src"))?;
        fs::write(root.join("src/main.rs"), "fn main() {}")?;
        fs::write(root.join("Cargo.toml"), "[package]")?;
        fs::write(root.join("alpha.txt"), "")?;
        fs::write(root.join(".hidden"), "")?;

        let root_str = root.to_string_lossy().to_string();
        let src_str = root.join("src").to_string_lossy().to_string();

        // Collapsed, hidden filtered out
        let nodes = build_tree(&root_str, &[], false);
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["src", "alpha.txt", "Cargo.toml"]);
        assert!(nodes[0].is_dir && !nodes[0].expanded);

        // Expanded src + show hidden
        let nodes = build_tree(&root_str, &[src_str], true);
        let summary: Vec<(&str, usize, bool)> = nodes
            .iter()
            .map(|n| (n.name.as_str(), n.depth, n.is_dir))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("src", 0, true),
                ("main.rs", 1, false),
                (".hidden", 0, false),
                ("alpha.txt", 0, false),
                ("Cargo.toml", 0, false),
            ]
        );

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn file_icon_matches_exact_names_extensions_and_fallback() {
        assert_eq!(file_icon("Cargo.toml"), "");
        assert_eq!(file_icon("init.lua"), "");
        assert_eq!(file_icon("README.md"), "󰍔");
        assert_eq!(file_icon(".gitignore"), "");
        assert_eq!(file_icon("unknown.xyz"), "󰈔");
        assert_eq!(file_icon("NOEXT"), "󰈔");
    }
}

/// Return a Nerd Font icon for `name` based on exact filename or extension.
/// Falls back to a generic file icon when unrecognized.
pub fn file_icon(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "cargo.toml" | "cargo.lock" => return "",
        "makefile" | "cmakelists.txt" => return "",
        "dockerfile" => return "󰡨",
        ".gitignore" | ".gitattributes" | ".gitmodules" => return "",
        "license" | "license.md" | "license.txt" => return "󰿃",
        "readme.md" | "readme.txt" => return "󰍔",
        _ => {}
    }

    let Some(ext) = Path::new(&lower).extension().and_then(|e| e.to_str()) else {
        return "󰈔";
    };
    match ext {
        "rs" => "",
        "lua" => "",
        "py" => "",
        "js" | "mjs" | "cjs" => "",
        "ts" | "mts" | "cts" => "",
        "jsx" | "tsx" => "",
        "go" => "",
        "c" | "h" => "",
        "cpp" | "cc" | "cxx" | "hpp" => "",
        "java" => "",
        "json" | "jsonc" => "",
        "toml" => "",
        "yaml" | "yml" => "",
        "md" | "markdown" => "",
        "sh" | "bash" | "zsh" | "fish" => "",
        "html" | "htm" => "",
        "css" | "scss" | "sass" => "",
        "sql" => "",
        "xml" | "svg" => "󰗀",
        "txt" => "",
        "log" => "",
        "lock" => "",
        "zip" | "tar" | "gz" | "7z" => "",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" => "",
        _ => "󰈔",
    }
}

/// Create a file or directory (when `rel_input` ends with `/` or `\`) inside `parent_dir`.
pub fn create_entry(parent_dir: &Path, rel_input: &str) -> anyhow::Result<PathBuf> {
    let trimmed = rel_input.trim();
    if trimmed.is_empty() {
        bail!("name cannot be empty");
    }
    let is_dir = trimmed.ends_with('/') || trimmed.ends_with('\\');
    let clean = trimmed.trim_end_matches(['/', '\\']);
    if clean.is_empty() {
        bail!("name cannot be empty");
    }
    let target = parent_dir.join(clean);
    if target.exists() {
        bail!("target already exists: {}", target.display());
    }
    if is_dir {
        fs::create_dir_all(&target)
            .with_context(|| format!("failed to create directory {}", target.display()))?;
    } else {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create parent dir {}", parent.display()))?;
        }
        fs::File::create(&target)
            .with_context(|| format!("failed to create file {}", target.display()))?;
    }
    Ok(target)
}

/// Rename `path` to `new_name` within the same parent directory.
pub fn rename_entry(path: &Path, new_name: &str) -> anyhow::Result<PathBuf> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() || trimmed.contains('/') || trimmed.contains('\\') {
        bail!("invalid name: {trimmed}");
    }
    let parent = path
        .parent()
        .with_context(|| format!("no parent directory for {}", path.display()))?;
    let target = parent.join(trimmed);
    if target == path {
        return Ok(target);
    }
    if target.exists() {
        bail!("target already exists: {}", target.display());
    }
    fs::rename(path, &target).with_context(|| {
        format!(
            "failed to rename {} to {}",
            path.display(),
            target.display()
        )
    })?;
    Ok(target)
}

/// Delete a file or directory.
pub fn delete_entry(path: &Path) -> anyhow::Result<()> {
    if !path.exists() {
        bail!("path does not exist: {}", path.display());
    }
    if path.is_dir() {
        fs::remove_dir_all(path)
            .with_context(|| format!("failed to delete directory {}", path.display()))?;
    } else {
        fs::remove_file(path)
            .with_context(|| format!("failed to delete file {}", path.display()))?;
    }
    Ok(())
}

/// Iteratively copy a file or directory into `dest_dir` (no recursion).
pub fn copy_entry(src: &Path, dest_dir: &Path) -> anyhow::Result<PathBuf> {
    let name = src
        .file_name()
        .with_context(|| format!("invalid source path {}", src.display()))?;
    let target_root = dest_dir.join(name);
    if target_root.exists() {
        bail!("target already exists: {}", target_root.display());
    }
    if src.is_dir() && target_root.starts_with(src) {
        bail!(
            "cannot copy directory into itself: {}",
            target_root.display()
        );
    }

    if src.is_file() {
        fs::copy(src, &target_root).with_context(|| {
            format!(
                "failed to copy {} to {}",
                src.display(),
                target_root.display()
            )
        })?;
        return Ok(target_root);
    }

    // Explicit stack of (src_dir, dst_dir) pairs to avoid recursion.
    let mut stack = vec![(src.to_path_buf(), target_root.clone())];
    while let Some((cur_src, cur_dst)) = stack.pop() {
        fs::create_dir_all(&cur_dst)
            .with_context(|| format!("failed to create directory {}", cur_dst.display()))?;
        let entries = fs::read_dir(&cur_src)
            .with_context(|| format!("failed to read directory {}", cur_src.display()))?;
        for entry in entries {
            let entry = entry
                .with_context(|| format!("failed to read dir entry in {}", cur_src.display()))?;
            let child_src = entry.path();
            let child_dst = cur_dst.join(entry.file_name());
            if child_src.is_dir() {
                stack.push((child_src, child_dst));
            } else {
                fs::copy(&child_src, &child_dst).with_context(|| {
                    format!(
                        "failed to copy {} to {}",
                        child_src.display(),
                        child_dst.display()
                    )
                })?;
            }
        }
    }
    Ok(target_root)
}

/// Move a file or directory into `dest_dir` (falls back to copy + delete across filesystems).
pub fn move_entry(src: &Path, dest_dir: &Path) -> anyhow::Result<PathBuf> {
    let name = src
        .file_name()
        .with_context(|| format!("invalid source path {}", src.display()))?;
    let target = dest_dir.join(name);
    if target == src {
        return Ok(target);
    }
    if target.exists() {
        bail!("target already exists: {}", target.display());
    }
    if src.is_dir() && target.starts_with(src) {
        bail!("cannot move directory into itself: {}", target.display());
    }
    if fs::rename(src, &target).is_ok() {
        return Ok(target);
    }
    let copied = copy_entry(src, dest_dir)?;
    delete_entry(src)?;
    Ok(copied)
}

#[cfg(test)]
mod fs_ops_tests {
    use super::*;

    #[test]
    fn create_rename_copy_move_and_delete_round_trip() -> anyhow::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "nvim_tree_ops_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root)?;

        let dir = create_entry(&root, "sub/")?;
        assert!(dir.is_dir());

        let file = create_entry(&dir, "a.txt")?;
        assert!(file.is_file());
        fs::write(&file, "hello")?;

        let renamed = rename_entry(&file, "b.txt")?;
        assert!(renamed.is_file());
        assert!(!file.exists());

        let dest = create_entry(&root, "dest/")?;
        let copied_dir = copy_entry(&dir, &dest)?;
        assert!(copied_dir.join("b.txt").is_file());

        let moved_file = move_entry(&renamed, &dest)?;
        assert!(moved_file.is_file());
        assert!(!renamed.exists());

        delete_entry(&copied_dir)?;
        assert!(!copied_dir.exists());

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
