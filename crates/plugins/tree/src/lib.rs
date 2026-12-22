//! Project file tree scanner and Settings schema for `nvim_core`.

pub mod lua;

use std::{collections::HashSet, fs, path::Path};

pub use lua::TreePlugin;
use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// A flattened node in the rendered project tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeNode {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
}

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "tree";

/// Strongly-typed setting keys declared by the `tree` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const TOGGLE: SettingKey<Vec<String>> = SettingKey::new("toggle");
    pub const WIDTH: SettingKey<i64> = SettingKey::new("width");
    pub const SHOW_HIDDEN: SettingKey<bool> = SettingKey::new("show_hidden");
    pub const GIT_STATUS: SettingKey<bool> = SettingKey::new("git_status");
    pub const AUTO_OPEN: SettingKey<bool> = SettingKey::new("auto_open");
}

/// Returns the settings schema declared by the `tree` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Tree".into(),
        settings: vec![
            SettingItem {
                key: keys::TOGGLE.key.into(),
                label: "Toggle tree".into(),
                description: "Keymap to toggle the left project file tree sidebar.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>e".into()]),
            },
            SettingItem {
                key: keys::WIDTH.key.into(),
                label: "Sidebar width".into(),
                description: "Width of the file tree sidebar in columns.".into(),
                kind: SettingKind::Int {
                    min: Some(18),
                    max: Some(80),
                },
                default: SettingValue::Int(30),
            },
            SettingItem {
                key: keys::SHOW_HIDDEN.key.into(),
                label: "Show hidden files".into(),
                description: "Display dotfiles and hidden directories in the tree.".into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(false),
            },
            SettingItem {
                key: keys::GIT_STATUS.key.into(),
                label: "Git status".into(),
                description: "Show Git status indicators and propagate them to parent directories."
                    .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
            SettingItem {
                key: keys::AUTO_OPEN.key.into(),
                label: "Auto open".into(),
                description:
                    "Automatically open the file tree when starting nvim with no file arguments."
                        .into(),
                kind: SettingKind::Bool,
                default: SettingValue::Bool(true),
            },
        ],
    }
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
    fn plugin_spec_declares_tree_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "tree");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["toggle", "width", "show_hidden", "git_status", "auto_open"]
        );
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
}
