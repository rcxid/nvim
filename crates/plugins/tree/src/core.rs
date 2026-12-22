//! Pure project file tree scanner (zero `mlua` dependency).

use std::{collections::HashSet, fs, path::Path};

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
