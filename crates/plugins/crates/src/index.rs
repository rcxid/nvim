//! Local Cargo registry index reader and lightweight semver comparison (zero `mlua`).

use std::{
    cmp::Ordering,
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

use chrono::DateTime;
use serde::Deserialize;

/// Parsed numeric semver tuple with optional pre-release flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Semver {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: String,
}

impl Semver {
    pub fn is_prerelease(&self) -> bool {
        !self.prerelease.is_empty()
    }
}

impl Ord for Semver {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(
                || match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    _ => self.prerelease.cmp(&other.prerelease),
                },
            )
    }
}

impl PartialOrd for Semver {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Parse a Cargo version string or simple requirement (`"1.2.3"`, `"^1.2"`, `"~1.2.3"`).
pub fn parse_semver(raw: &str) -> Option<Semver> {
    let cleaned = raw
        .trim()
        .trim_start_matches(['^', '~', '=', '>', '<', ' ']);
    let (core, prerelease) = match cleaned.split_once('-') {
        Some((c, pre)) => (c, pre.split('+').next().unwrap_or(pre).to_string()),
        None => (cleaned.split('+').next().unwrap_or(cleaned), String::new()),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let patch = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    Some(Semver {
        major,
        minor,
        patch,
        prerelease,
    })
}

/// Single crate version record parsed from a Cargo index JSON line.
#[derive(Debug, Clone, Deserialize)]
pub struct CrateVersionInfo {
    pub vers: String,
    #[serde(default)]
    pub yanked: bool,
    #[serde(default)]
    pub features: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub pubtime: Option<String>,
}

/// Parse a Cargo duration string like `"3 days"`, `"72 hours"`, `"30 mins"`, `"2 weeks"`.
pub fn parse_duration_str(raw: &str) -> Option<Duration> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.split_whitespace();
    let num_str = parts.next()?;
    let value = num_str.parse::<u64>().ok()?;
    let unit = parts.next().unwrap_or("secs").to_ascii_lowercase();
    let secs_per_unit = match unit.as_str() {
        "s" | "sec" | "secs" | "second" | "seconds" => 1u64,
        "m" | "min" | "mins" | "minute" | "minutes" => 60,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
        "d" | "day" | "days" => 86_400,
        "w" | "week" | "weeks" => 604_800,
        _ => return None,
    };
    Some(Duration::from_secs(value.saturating_mul(secs_per_unit)))
}

fn read_min_publish_age_from_file(path: &Path) -> Option<Duration> {
    let content = fs::read_to_string(path).ok()?;
    let parsed: toml::Value = toml::from_str(&content).ok()?;
    let raw = parsed
        .get("registry")
        .and_then(|r| r.get("global-min-publish-age"))
        .and_then(toml::Value::as_str)?;
    parse_duration_str(raw)
}

/// Resolve `[registry] global-min-publish-age` from project `.cargo/config.toml`
/// or global `$CARGO_HOME/config.toml` (falling back to `~/.cargo/config.toml`).
pub fn read_min_publish_age(workspace_root: Option<&Path>) -> Option<Duration> {
    if let Some(root) = workspace_root {
        for rel in [".cargo/config.toml", ".cargo/config"] {
            if let Some(dur) = read_min_publish_age_from_file(&root.join(rel)) {
                return Some(dur);
            }
        }
    }
    let cargo_home = env::var("CARGO_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".cargo"))
        });
    if let Some(home) = cargo_home {
        for rel in ["config.toml", "config"] {
            if let Some(dur) = read_min_publish_age_from_file(&home.join(rel)) {
                return Some(dur);
            }
        }
    }
    None
}

/// Return `true` if `ver` has a `pubtime` timestamp newer than `min_age` relative to `now`.
pub fn is_in_cooldown(ver: &CrateVersionInfo, min_age: Option<Duration>, now: SystemTime) -> bool {
    let Some(required) = min_age else {
        return false;
    };
    let Some(ref raw_time) = ver.pubtime else {
        return false;
    };
    let Ok(parsed) = DateTime::parse_from_rfc3339(raw_time) else {
        return false;
    };
    let published: SystemTime = parsed.into();
    match now.duration_since(published) {
        Ok(elapsed) => elapsed < required,
        // Future timestamp relative to local clock is treated as still cooling down.
        Err(_) => true,
    }
}

/// Classification of an installed/declared version against the newest available version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpgradeKind {
    UpToDate,
    Compatible,
    Major,
    Yanked,
}

/// Relative Cargo registry index path for a crate name (per Cargo spec).
pub fn index_relative_path(crate_name: &str) -> PathBuf {
    let lower = crate_name.to_ascii_lowercase();
    match lower.len() {
        1 => PathBuf::from("1").join(&lower),
        2 => PathBuf::from("2").join(&lower),
        3 => PathBuf::from("3").join(&lower[..1]).join(&lower),
        _ => PathBuf::from(&lower[..2]).join(&lower[2..4]).join(&lower),
    }
}

fn find_cargo_index_dirs() -> Vec<PathBuf> {
    let cargo_home = env::var("CARGO_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".cargo"))
        });
    let Some(home) = cargo_home else {
        return Vec::new();
    };
    let index_root = home.join("registry").join("index");
    let Ok(entries) = fs::read_dir(index_root) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            dirs.push(path);
        }
    }
    dirs
}

/// Parse Cargo index records from either raw newline-delimited index files or
/// NUL-delimited `.cache/` files (`<header>\0<vers>\0<json>\0...`).
pub fn parse_index_lines(content: &str) -> Vec<CrateVersionInfo> {
    let mut out = Vec::new();
    for segment in content.split(['\0', '\n']) {
        let trimmed = segment.trim();
        if !trimmed.starts_with('{') {
            continue;
        }
        if let Ok(info) = serde_json::from_str::<CrateVersionInfo>(trimmed) {
            out.push(info);
        }
    }
    out
}

/// Look up cached versions for `crate_name` inside local `$CARGO_HOME/registry/index/`.
pub fn read_local_index(crate_name: &str) -> Vec<CrateVersionInfo> {
    let rel = index_relative_path(crate_name);
    for dir in find_cargo_index_dirs() {
        for candidate in [dir.join(&rel), dir.join(".cache").join(&rel)] {
            if candidate.is_file() {
                if let Ok(bytes) = fs::read(&candidate) {
                    let text = String::from_utf8_lossy(&bytes);
                    let versions = parse_index_lines(&text);
                    if !versions.is_empty() {
                        return versions;
                    }
                }
            }
        }
    }
    Vec::new()
}

/// Select the highest non-yanked version from `versions` respecting optional publish-age cooldown.
pub fn latest_version(
    versions: &[CrateVersionInfo],
    include_prerelease: bool,
    min_publish_age: Option<Duration>,
) -> Option<String> {
    let now = SystemTime::now();
    versions
        .iter()
        .filter(|v| !v.yanked)
        .filter(|v| !is_in_cooldown(v, min_publish_age, now))
        .filter_map(|v| {
            let sem = parse_semver(&v.vers)?;
            if !include_prerelease && sem.is_prerelease() {
                return None;
            }
            Some((sem, &v.vers))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, vers)| vers.clone())
}

/// Classify `current_ver` relative to `versions` and `latest`.
pub fn classify_upgrade(
    current_ver: &str,
    versions: &[CrateVersionInfo],
    latest: Option<&str>,
) -> UpgradeKind {
    if versions.iter().any(|v| v.vers == current_ver && v.yanked) {
        return UpgradeKind::Yanked;
    }
    let Some(latest_str) = latest else {
        return UpgradeKind::UpToDate;
    };
    let (Some(cur), Some(lat)) = (parse_semver(current_ver), parse_semver(latest_str)) else {
        return UpgradeKind::UpToDate;
    };
    if lat <= cur {
        UpgradeKind::UpToDate
    } else if lat.major > cur.major {
        UpgradeKind::Major
    } else {
        UpgradeKind::Compatible
    }
}

/// Return `true` when `path` exists and its mtime is within `ttl_mins`.
pub fn is_cache_fresh(path: &Path, ttl_mins: u64) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    let Ok(elapsed) = SystemTime::now().duration_since(modified) else {
        return false;
    };
    elapsed <= Duration::from_secs(ttl_mins.saturating_mul(60))
}

/// Read cached Sparse Index data from `<cache_dir>/<rel>` if still fresh.
pub fn read_disk_cache(cache_dir: &Path, crate_name: &str, ttl_mins: u64) -> Vec<CrateVersionInfo> {
    let path = cache_dir.join(index_relative_path(crate_name));
    if !is_cache_fresh(&path, ttl_mins) {
        return Vec::new();
    }
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    parse_index_lines(&String::from_utf8_lossy(&bytes))
}

/// Fetch a crate's Sparse Index entry via `curl` and persist it under `cache_dir`.
/// Safe to invoke from a background `std::thread` (zero Lua / Neovim API calls).
pub fn fetch_sparse_index(
    cache_dir: &Path,
    crate_name: &str,
) -> Result<Vec<CrateVersionInfo>, String> {
    let rel = index_relative_path(crate_name);
    let url = format!(
        "https://index.crates.io/{}",
        rel.to_string_lossy().replace('\\', "/")
    );
    let output = Command::new("curl")
        .args(["-fsSL", "--max-time", "15", &url])
        .output()
        .map_err(|e| format!("failed to run curl for '{crate_name}': {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("curl failed for '{crate_name}': {}", stderr.trim()));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let versions = parse_index_lines(&text);
    if versions.is_empty() {
        return Err(format!("empty index response for '{crate_name}'"));
    }

    let dest = cache_dir.join(&rel);
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&dest, output.stdout);
    Ok(versions)
}

/// Check whether `path` is a `Cargo.toml` file.
pub fn is_cargo_toml(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()) == Some("Cargo.toml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_relative_path_follows_cargo_spec() {
        assert_eq!(index_relative_path("a"), PathBuf::from("1/a"));
        assert_eq!(index_relative_path("cc"), PathBuf::from("2/cc"));
        assert_eq!(index_relative_path("syn"), PathBuf::from("3/s/syn"));
        assert_eq!(index_relative_path("serde"), PathBuf::from("se/rd/serde"));
    }

    #[test]
    fn semver_and_upgrade_classification_work() {
        let versions = vec![
            CrateVersionInfo {
                vers: "1.0.10".into(),
                yanked: false,
                features: BTreeMap::new(),
                pubtime: None,
            },
            CrateVersionInfo {
                vers: "1.1.0".into(),
                yanked: false,
                features: BTreeMap::new(),
                pubtime: None,
            },
            CrateVersionInfo {
                vers: "2.0.0-alpha.1".into(),
                yanked: false,
                features: BTreeMap::new(),
                pubtime: None,
            },
            CrateVersionInfo {
                vers: "0.9.0".into(),
                yanked: true,
                features: BTreeMap::new(),
                pubtime: None,
            },
        ];
        assert_eq!(
            latest_version(&versions, false, None).as_deref(),
            Some("1.1.0")
        );
        assert_eq!(
            latest_version(&versions, true, None).as_deref(),
            Some("2.0.0-alpha.1")
        );
        assert_eq!(
            classify_upgrade("1.0.10", &versions, Some("1.1.0")),
            UpgradeKind::Compatible
        );
        assert_eq!(
            classify_upgrade("1.0.10", &versions, Some("2.0.0")),
            UpgradeKind::Major
        );
        assert_eq!(
            classify_upgrade("0.9.0", &versions, Some("1.1.0")),
            UpgradeKind::Yanked
        );
        assert_eq!(
            classify_upgrade("1.1.0", &versions, Some("1.1.0")),
            UpgradeKind::UpToDate
        );
    }

    #[test]
    fn parse_index_lines_handles_nul_delimited_cargo_cache() {
        let cache = "\x03\x02\0etag: \"abc\"\01.0.0\0{\"vers\":\"1.0.0\",\"yanked\":false,\"features\":{\"default\":[]}}\01.0.1\0{\"vers\":\"1.0.1\",\"yanked\":true,\"features\":{\"derive\":[]}}\0";
        let parsed = parse_index_lines(cache);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].vers, "1.0.0");
        assert!(parsed[0].features.contains_key("default"));
        assert!(parsed[1].yanked);
        assert!(parsed[1].features.contains_key("derive"));
    }

    #[test]
    fn parse_duration_and_cooldown_work() {
        assert_eq!(
            parse_duration_str("3 days"),
            Some(Duration::from_secs(3 * 86_400))
        );
        assert_eq!(
            parse_duration_str("72 hours"),
            Some(Duration::from_secs(72 * 3600))
        );
        assert_eq!(parse_duration_str("invalid"), None);

        let now = SystemTime::now();
        let old = CrateVersionInfo {
            vers: "1.0.0".into(),
            yanked: false,
            features: BTreeMap::new(),
            pubtime: Some("2020-01-01T00:00:00Z".into()),
        };
        let future = CrateVersionInfo {
            vers: "1.0.1".into(),
            yanked: false,
            features: BTreeMap::new(),
            pubtime: Some("2099-01-01T00:00:00Z".into()),
        };
        let min_age = Some(Duration::from_secs(3 * 86_400));
        assert!(!is_in_cooldown(&old, min_age, now));
        assert!(is_in_cooldown(&future, min_age, now));
        assert!(!is_in_cooldown(&future, None, now));
    }
}
