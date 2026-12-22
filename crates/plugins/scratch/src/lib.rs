//! Persistent scratch file manager and Settings schema for `nvim_core`.

pub mod lua;

use std::{
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader},
    path::{Component, Path},
    time::{SystemTime, UNIX_EPOCH},
};

pub use lua::ScratchPlugin;
use nvim_core_types::settings::{PluginSpec, SettingItem, SettingKind, SettingValue};

/// Metadata for a single managed scratch file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScratchFile {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified_secs: u64,
}

/// Canonical identifier used by both `Plugin::NAME` and `PluginSpec::id`.
pub const PLUGIN_ID: &str = "scratch";

/// Strongly-typed setting keys declared by the `scratch` plugin.
pub mod keys {
    use nvim_core_types::settings::SettingKey;

    pub const NEW: SettingKey<Vec<String>> = SettingKey::new("new");
    pub const LIST: SettingKey<Vec<String>> = SettingKey::new("list");
    pub const DEFAULT_EXT: SettingKey<String> = SettingKey::new("default_ext");
    pub const FILE_TYPES: SettingKey<Vec<String>> = SettingKey::new("file_types");
    pub const PREVIEW_LINES: SettingKey<i64> = SettingKey::new("preview_lines");
}

/// Returns the settings schema declared by the `scratch` plugin.
pub fn plugin_spec() -> PluginSpec {
    PluginSpec {
        id: PLUGIN_ID.into(),
        name: "Scratch".into(),
        settings: vec![
            SettingItem {
                key: keys::NEW.key.into(),
                label: "New scratch file".into(),
                description: "Pick a file type (or add a custom one) and create a new scratch file."
                    .into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>sn".into()]),
            },
            SettingItem {
                key: keys::LIST.key.into(),
                label: "List scratch files".into(),
                description: "Open the dual-pane scratch file list and preview window.".into(),
                kind: SettingKind::Keymap {
                    modes: vec!["n".into()],
                },
                default: SettingValue::StringList(vec!["<leader>sl".into()]),
            },
            SettingItem {
                key: keys::DEFAULT_EXT.key.into(),
                label: "Default extension".into(),
                description: "Fallback file extension when creating scratch files.".into(),
                kind: SettingKind::String,
                default: SettingValue::String("md".into()),
            },
            SettingItem {
                key: keys::FILE_TYPES.key.into(),
                label: "File types".into(),
                description:
                    "Selectable file extensions when creating a scratch file. Custom entries are appended automatically."
                        .into(),
                kind: SettingKind::StringList,
                default: SettingValue::StringList(vec![
                    "md".into(),
                    "txt".into(),
                    "lua".into(),
                    "rs".into(),
                    "json".into(),
                    "toml".into(),
                ]),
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
        ],
    }
}

/// Normalize a file extension string (trim whitespace, strip leading dots, lowercase).
pub fn normalize_ext(ext: &str) -> Result<String, String> {
    let cleaned = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if cleaned.is_empty() {
        return Err("file extension cannot be empty".into());
    }
    if cleaned
        .chars()
        .any(|c| c == '/' || c == '\\' || c == ':' || c == '\0' || c.is_whitespace())
    {
        return Err(format!("invalid file extension: {ext}"));
    }
    Ok(cleaned)
}

fn validate_file_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("file name cannot be empty".into());
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return Err(format!(
            "file name must not contain path separators: {trimmed}"
        ));
    }
    let path = Path::new(trimmed);
    let mut parts = path.components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(_)), None) => Ok(trimmed.to_string()),
        _ => Err(format!("invalid file name: {trimmed}")),
    }
}

/// Convert Unix timestamp seconds to UTC `YYYYMMDD` (Howard Hinnant's civil-from-days).
fn utc_yyyymmdd() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        // safe: `u64::MAX / 86_400` (~2.1e14) fits comfortably in i64.
        .map(|d| (d.as_secs() / 86_400) as i64)
        .unwrap_or(0);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    // safe: `z - era * 146_097` is always in `0..=146_096`.
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    // safe: `yoe` is always in `0..=399`.
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}{m:02}{d:02}")
}

fn validate_date_yyyymmdd(date: &str) -> String {
    let trimmed = date.trim();
    if trimmed.len() == 8 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        trimmed.to_string()
    } else {
        utc_yyyymmdd()
    }
}

fn next_daily_name(root: &Path, date: &str, ext: &str) -> String {
    let prefix = format!("scratch-{date}-");
    let mut max_seq: Option<u32> = None;

    if let Ok(read_dir) = fs::read_dir(root) {
        for entry in read_dir.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(rest) = name.strip_prefix(&prefix) else {
                continue;
            };
            let seq_part = rest.split('.').next().unwrap_or("");
            if seq_part.len() == 6 && seq_part.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(n) = seq_part.parse::<u32>() {
                    max_seq = Some(max_seq.map_or(n, |cur| cur.max(n)));
                }
            }
        }
    }

    let mut seq = max_seq.map_or(0, |n| n.saturating_add(1));
    loop {
        let candidate = format!("{prefix}{seq:06}.{ext}");
        if !root.join(&candidate).exists() {
            return candidate;
        }
        seq = seq.saturating_add(1);
    }
}

/// Create a new scratch file inside `dir` using an explicit `YYYYMMDD` date string
/// for daily sequence auto-naming (`scratch-YYYYMMDD-NNNNNN.<ext>`, starting at `000000`).
pub fn create_file_with_date(
    dir: &str,
    name_or_empty: &str,
    ext: &str,
    date_yyyymmdd: &str,
) -> Result<String, String> {
    let safe_ext = normalize_ext(ext)?;
    let root = Path::new(dir);
    fs::create_dir_all(root).map_err(|e| format!("failed to create scratch directory: {e}"))?;

    let raw_name = name_or_empty.trim();
    let final_name = if raw_name.is_empty() {
        let date = validate_date_yyyymmdd(date_yyyymmdd);
        next_daily_name(root, &date, &safe_ext)
    } else {
        let validated = validate_file_name(raw_name)?;
        if Path::new(&validated).extension().is_some() {
            validated
        } else {
            format!("{validated}.{safe_ext}")
        }
    };

    let full_path = root.join(&final_name);
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&full_path)
        .map_err(|e| format!("failed to create scratch file {}: {e}", full_path.display()))?;

    Ok(full_path.to_string_lossy().to_string())
}

/// Create a new scratch file inside `dir` (uses UTC date when auto-naming).
pub fn create_file(dir: &str, name_or_empty: &str, ext: &str) -> Result<String, String> {
    create_file_with_date(dir, name_or_empty, ext, &utc_yyyymmdd())
}

/// List all regular files inside `dir`, sorted by most recently modified first.
pub fn list_files(dir: &str) -> Vec<ScratchFile> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut files = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let modified_secs = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        files.push(ScratchFile {
            path: path.to_string_lossy().to_string(),
            name,
            size: meta.len(),
            modified_secs,
        });
    }

    files.sort_by(|a, b| {
        b.modified_secs
            .cmp(&a.modified_secs)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    files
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

/// Delete a scratch file only if it resolves strictly inside `dir`.
pub fn delete_file(dir: &str, target: &str) -> Result<(), String> {
    let root = fs::canonicalize(dir).map_err(|e| format!("invalid scratch directory: {e}"))?;
    let file_path = fs::canonicalize(target).map_err(|e| format!("scratch file not found: {e}"))?;
    if !file_path.starts_with(&root) || file_path == root {
        return Err("refusing to delete file outside scratch directory".into());
    }
    let meta = fs::metadata(&file_path).map_err(|e| format!("failed to stat file: {e}"))?;
    if !meta.is_file() {
        return Err("target path is not a regular file".into());
    }
    fs::remove_file(&file_path).map_err(|e| format!("failed to delete scratch file: {e}"))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn temp_dir(label: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("nvim_scratch_{label}_{nanos}"));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn plugin_spec_declares_scratch_settings() {
        let spec = plugin_spec();
        assert_eq!(spec.id, "scratch");
        let keys: Vec<&str> = spec.settings.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(
            keys,
            vec!["new", "list", "default_ext", "file_types", "preview_lines"]
        );
    }

    #[test]
    fn normalize_ext_cleans_and_validates() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(normalize_ext("  .SQL ")?, "sql");
        assert_eq!(normalize_ext("rs")?, "rs");
        assert!(normalize_ext("").is_err());
        assert!(normalize_ext("a/b").is_err());
        Ok(())
    }

    #[test]
    fn create_list_preview_and_delete_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir("roundtrip")?;
        let dir_str = dir.to_string_lossy().to_string();

        let created = create_file(&dir_str, "note", "md")?;
        assert!(created.ends_with("/note.md") || created.ends_with("\\note.md"));
        assert!(
            create_file(&dir_str, "note.md", "md").is_err(),
            "no overwrite"
        );

        let auto_named = create_file_with_date(&dir_str, "", ".sql", "20261221")?;
        assert!(auto_named.ends_with("scratch-20261221-000000.sql"));

        let auto_second = create_file_with_date(&dir_str, "", "md", "20261221")?;
        assert!(auto_second.ends_with("scratch-20261221-000001.md"));

        let auto_next_day = create_file_with_date(&dir_str, "", "md", "20261222")?;
        assert!(auto_next_day.ends_with("scratch-20261222-000000.md"));

        assert!(create_file(&dir_str, "../escape", "md").is_err());
        assert!(create_file(&dir_str, "sub/file", "md").is_err());

        fs::write(&created, "line1\nline2\nline3\n")?;
        let preview = read_preview(&created, 2)?;
        assert_eq!(preview, vec!["line1", "line2"]);

        let files = list_files(&dir_str);
        assert_eq!(files.len(), 4);

        delete_file(&dir_str, &created)?;
        assert_eq!(list_files(&dir_str).len(), 3);

        let outside_dir = temp_dir("outside")?;
        let outside = outside_dir.join("keep.txt");
        fs::write(&outside, "keep")?;
        assert!(delete_file(&dir_str, &outside.to_string_lossy()).is_err());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside_dir);
        Ok(())
    }
}
