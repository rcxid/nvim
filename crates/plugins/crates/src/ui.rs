//! Neovim `extmark` virtual text hints and `gd` workspace jump for `Cargo.toml`.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{self, TryRecvError},
    thread,
};

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::{nvim, plugin::Plugin};
use nvim_ui::{
    components::{
        Popup, PopupOpts, Toast, ToastHandle, ToastLevel, ToastOpts, format_progress_bar,
        viewport_rect,
    },
    layout::WinRect,
    renderer::PaneView,
};

use crate::{
    CratesPlugin,
    completion::{
        CompletionKind, detect_completion, feature_candidates, option_candidates,
        version_candidates,
    },
    config::keys,
    edit,
    index::{self, CrateVersionInfo, UpgradeKind, classify_upgrade, latest_version},
    workspace::{DeclaredDep, WorkspaceInfo, load_workspace},
};

const POLL_INTERVAL_MS: u64 = 150;

#[derive(Default)]
struct CratesState {
    ns: Option<i64>,
    setup_done: bool,
    fetching: bool,
    index_cache: HashMap<String, Vec<CrateVersionInfo>>,
}

enum FetchEvent {
    Progress {
        done: usize,
        total: usize,
        pkg: String,
        versions: Option<Vec<CrateVersionInfo>>,
    },
    Done {
        updated: usize,
        failed: usize,
    },
}

fn cache_dir(lua: &Lua) -> Option<PathBuf> {
    let base = nvim::api(lua).ok()?.stdpath("data").ok()?;
    Some(Path::new(&base).join("nvim_core").join("crates_cache"))
}

struct HintDisplay {
    text: String,
    hl: &'static str,
}

fn ensure_ns(lua: &Lua) -> LuaResult<i64> {
    if let Some(ns) = nvim::state_ref::<CratesState>(lua)?.ns {
        return Ok(ns);
    }
    let ns = nvim::api(lua)?.create_namespace("nvim_core_crates")?;
    nvim::state_mut::<CratesState>(lua)?.ns = Some(ns);
    Ok(ns)
}

fn get_cached_versions(lua: &Lua, pkg: &str) -> Vec<CrateVersionInfo> {
    if let Ok(st) = nvim::state_ref::<CratesState>(lua) {
        if let Some(hit) = st.index_cache.get(pkg) {
            return hit.clone();
        }
    }
    let ttl_i64 = CratesPlugin::settings(lua)
        .get(keys::CACHE_TTL_MINS)
        .clamp(5, 10080);
    let ttl_mins = u64::try_from(ttl_i64).unwrap_or(120);

    let mut versions = cache_dir(lua)
        .map(|dir| index::read_disk_cache(&dir, pkg, ttl_mins))
        .unwrap_or_default();
    if versions.is_empty() {
        versions = index::read_local_index(pkg);
    }
    if let Ok(mut st) = nvim::state_mut::<CratesState>(lua) {
        st.index_cache.insert(pkg.to_string(), versions.clone());
    }
    versions
}

fn build_hint(
    lua: &Lua,
    dep: &DeclaredDep,
    ws: &WorkspaceInfo,
    show_prerelease: bool,
    workspace_hints: bool,
    min_age_hints: Option<std::time::Duration>,
) -> Option<HintDisplay> {
    if dep.is_path {
        return Some(HintDisplay {
            text: "  path".to_string(),
            hl: "Comment",
        });
    }
    if dep.is_git {
        return Some(HintDisplay {
            text: "  git".to_string(),
            hl: "Comment",
        });
    }

    let (resolved_pkg, current_ver) = if dep.workspace {
        if !workspace_hints {
            return None;
        }
        let root_dep = ws.workspace_deps.get(&dep.alias);
        if let Some(rd) = root_dep {
            if rd.is_path {
                return Some(HintDisplay {
                    text: "  path".to_string(),
                    hl: "Comment",
                });
            }
            if rd.is_git {
                return Some(HintDisplay {
                    text: "  git".to_string(),
                    hl: "Comment",
                });
            }
            let ver = rd.version.clone().or_else(|| {
                ws.locked_versions
                    .get(&rd.package)
                    .and_then(|v| v.first().cloned())
            });
            (rd.package.clone(), ver)
        } else {
            return Some(HintDisplay {
                text: "  (unresolved)".to_string(),
                hl: "DiagnosticWarn",
            });
        }
    } else {
        let ver = dep.version.clone().or_else(|| {
            ws.locked_versions
                .get(&dep.package)
                .and_then(|v| v.first().cloned())
        });
        (dep.package.clone(), ver)
    };

    let Some(cur_ver) = current_ver else {
        return None;
    };

    let versions = get_cached_versions(lua, &resolved_pkg);
    let latest = latest_version(&versions, show_prerelease, min_age_hints);
    let kind = classify_upgrade(&cur_ver, &versions, latest.as_deref());

    let mut hint = match kind {
        UpgradeKind::Yanked => HintDisplay {
            text: format!("  {cur_ver} ⚠ yanked"),
            hl: "DiagnosticError",
        },
        UpgradeKind::Major => {
            let lat = latest.as_deref().unwrap_or(&cur_ver);
            HintDisplay {
                text: format!("  {cur_ver} ↑ {lat} (major)"),
                hl: "DiagnosticError",
            }
        }
        UpgradeKind::Compatible => {
            let lat = latest.as_deref().unwrap_or(&cur_ver);
            HintDisplay {
                text: format!("  {cur_ver} ↑ {lat}"),
                hl: "DiagnosticWarn",
            }
        }
        UpgradeKind::UpToDate => HintDisplay {
            text: format!("  ✓ {cur_ver}"),
            hl: "Comment",
        },
    };

    if let Some(locked) = ws.locked_versions.get(&resolved_pkg) {
        if locked.len() > 1 {
            hint.text
                .push_str(&format!("  ⚠ split: {}", locked.join(" / ")));
            if hint.hl == "Comment" {
                hint.hl = "DiagnosticWarn";
            }
        }
    }
    if !dep.workspace
        && dep.section != "workspace.dependencies"
        && ws.workspace_deps.contains_key(&dep.alias)
    {
        hint.text.push_str("  ⚠ in workspace");
        if hint.hl == "Comment" {
            hint.hl = "DiagnosticWarn";
        }
    }
    Some(hint)
}

fn render_buffer(lua: &Lua, buf: i64) -> LuaResult<()> {
    let settings = CratesPlugin::settings(lua);
    let enabled = settings.get(keys::ENABLED);
    let show_prerelease = settings.get(keys::SHOW_PRERELEASE);
    let workspace_hints = settings.get(keys::WORKSPACE_HINTS);
    let hide_cooldown_hints = settings.get(keys::COOLDOWN_HIDE_IN_HINTS);

    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf).unwrap_or(false) {
        return Ok(());
    }
    let name = api.buf_get_name(buf).unwrap_or_default();
    if name.is_empty() || !index::is_cargo_toml(Path::new(&name)) {
        return Ok(());
    }
    let ns = ensure_ns(lua)?;
    let _ = api.buf_clear_namespace(buf, ns, 0, -1);
    if !enabled {
        return Ok(());
    }

    let line_count = api.buf_line_count(buf).unwrap_or(0);
    drop(api);

    let ws = load_workspace(Path::new(&name));
    let ws_root = ws
        .root_manifest
        .as_deref()
        .and_then(Path::parent)
        .or_else(|| Path::new(&name).parent());
    let min_age_hints = if hide_cooldown_hints {
        index::read_min_publish_age(ws_root)
    } else {
        None
    };
    let api = nvim::api(lua)?;
    for dep in &ws.file_deps {
        let row = i64::try_from(dep.line).unwrap_or(-1);
        if row < 0 || row >= line_count {
            continue;
        }
        let Some(hint) = build_hint(
            lua,
            dep,
            &ws,
            show_prerelease,
            workspace_hints,
            min_age_hints,
        ) else {
            continue;
        };
        let _ = api.buf_set_extmark_eol(lua, buf, ns, row, &hint.text, hint.hl);
    }
    Ok(())
}

fn goto_workspace_dep(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let name = api.buf_get_name(buf).unwrap_or_default();
    if name.is_empty() || !index::is_cargo_toml(Path::new(&name)) {
        return Ok(());
    }
    let cur_row = api.win_get_cursor(0)?.row.saturating_sub(1);
    let cur_line = usize::try_from(cur_row).unwrap_or(0);
    drop(api);

    let ws = load_workspace(Path::new(&name));
    let Some(dep) = ws
        .file_deps
        .iter()
        .find(|d| d.line == cur_line && d.workspace)
    else {
        return nvim::api(lua)?.notify_info("crates: cursor is not on a `workspace = true` entry");
    };
    let Some(root_manifest) = ws.root_manifest.as_ref() else {
        return nvim::api(lua)?.notify_warn("crates: workspace root Cargo.toml not found");
    };
    let Some(root_dep) = ws.workspace_deps.get(&dep.alias) else {
        return nvim::api(lua)?.notify_warn(&format!(
            "crates: '{}' not found in [workspace.dependencies]",
            dep.alias
        ));
    };

    let target_path = root_manifest.to_string_lossy().to_string();
    let target_line = i64::try_from(root_dep.line + 1).ok();
    nvim::api(lua)?.open_in_editor(lua, &target_path, target_line, Some(1))
}

fn complete_at_cursor(lua: &Lua) -> LuaResult<()> {
    let settings = CratesPlugin::settings(lua);
    if !settings.get(keys::ENABLED) {
        return Ok(());
    }
    let show_prerelease = settings.get(keys::SHOW_PRERELEASE);
    let hide_cooldown_completion = settings.get(keys::COOLDOWN_HIDE_IN_COMPLETION);
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let name = api.buf_get_name(buf).unwrap_or_default();
    if name.is_empty() || !index::is_cargo_toml(Path::new(&name)) {
        return Ok(());
    }
    let pos = api.win_get_cursor(0)?;
    let line = api
        .buf_get_lines(buf, pos.row - 1, pos.row, false)
        .ok()
        .and_then(|mut v| v.pop())
        .unwrap_or_default();
    let col = usize::try_from(pos.col.max(0)).unwrap_or(0);
    drop(api);

    let Some(req) = detect_completion(&line, col) else {
        return Ok(());
    };

    let items = match req.kind {
        CompletionKind::OptionKey {
            prefix,
            existing_keys,
            has_workspace,
        } => option_candidates(&prefix, &existing_keys, has_workspace),
        CompletionKind::Version {
            alias,
            package,
            prefix,
        } => {
            let ws = load_workspace(Path::new(&name));
            let pkg = if package == alias {
                ws.workspace_deps
                    .get(&alias)
                    .map(|d| d.package.clone())
                    .unwrap_or(package)
            } else {
                package
            };
            let ws_root = ws
                .root_manifest
                .as_deref()
                .and_then(Path::parent)
                .or_else(|| Path::new(&name).parent());
            let min_age = if hide_cooldown_completion {
                index::read_min_publish_age(ws_root)
            } else {
                None
            };
            let versions = get_cached_versions(lua, &pkg);
            version_candidates(&versions, &prefix, show_prerelease, min_age)
        }
        CompletionKind::Feature {
            alias,
            package,
            declared_version,
            prefix,
            existing_features,
        } => {
            let (pkg, ver) = if declared_version.is_some() {
                (package, declared_version)
            } else {
                let ws = load_workspace(Path::new(&name));
                if let Some(rd) = ws.workspace_deps.get(&alias) {
                    (rd.package.clone(), rd.version.clone())
                } else {
                    (package, None)
                }
            };
            let versions = get_cached_versions(lua, &pkg);
            feature_candidates(&versions, ver.as_deref(), &prefix, &existing_features)
        }
    };

    if items.is_empty() {
        return Ok(());
    }

    let mut matches = Vec::with_capacity(items.len());
    for it in items {
        let entry = lua.create_table_with_capacity(0, 2)?;
        entry.set("word", it.word)?;
        entry.set("menu", it.menu)?;
        matches.push(entry);
    }
    nvim::api(lua)?.complete(req.start_col_1based, matches)
}

fn hover_crate(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let name = api.buf_get_name(buf).unwrap_or_default();
    if name.is_empty() || !index::is_cargo_toml(Path::new(&name)) {
        return Ok(());
    }
    let cur_row = api.win_get_cursor(0)?.row.saturating_sub(1);
    let cur_line = usize::try_from(cur_row).unwrap_or(0);
    drop(api);

    let settings = CratesPlugin::settings(lua);
    let show_prerelease = settings.get(keys::SHOW_PRERELEASE);
    let hide_cooldown = settings.get(keys::COOLDOWN_HIDE_IN_HINTS);
    let manifest_path = PathBuf::from(&name);
    let ws = load_workspace(&manifest_path);
    let Some(dep) = ws.file_deps.iter().find(|d| d.line == cur_line) else {
        return Ok(());
    };

    let (pkg, declared_ver, inherited) = if dep.workspace {
        if let Some(rd) = ws.workspace_deps.get(&dep.alias) {
            (rd.package.clone(), rd.version.clone(), true)
        } else {
            (dep.package.clone(), None, true)
        }
    } else {
        (dep.package.clone(), dep.version.clone(), false)
    };

    let ws_root = ws
        .root_manifest
        .as_deref()
        .and_then(Path::parent)
        .or_else(|| manifest_path.parent());
    let min_age = if hide_cooldown {
        index::read_min_publish_age(ws_root)
    } else {
        None
    };

    let versions = get_cached_versions(lua, &pkg);
    let latest_any = latest_version(&versions, show_prerelease, None);
    let latest_ok = latest_version(&versions, show_prerelease, min_age);
    let locked = ws.locked_versions.get(&pkg);

    let mut lines: Vec<StyledLine> = Vec::new();
    let title = if dep.alias == pkg {
        pkg.clone()
    } else {
        format!("{} ({pkg})", dep.alias)
    };
    lines.push(StyledLine::styled(title.clone(), "Title"));
    lines.push(StyledLine::empty());

    if let Some(v) = &declared_ver {
        let src = if inherited { " (workspace)" } else { "" };
        lines.push(StyledLine::plain(format!("Declared:  {v}{src}")));
    }
    if let Some(l) = locked {
        let hl = if l.len() > 1 {
            "DiagnosticWarn"
        } else {
            "Normal"
        };
        lines.push(StyledLine::styled(
            format!("Locked:    {}", l.join(", ")),
            hl,
        ));
    }
    if let Some(lat) = &latest_ok {
        lines.push(StyledLine::styled(
            format!("Latest:    {lat}"),
            "DiagnosticOk",
        ));
    }
    if latest_any != latest_ok {
        if let Some(raw_lat) = &latest_any {
            lines.push(StyledLine::styled(
                format!("Cooldown:  {raw_lat} (waiting publish-age)"),
                "DiagnosticWarn",
            ));
        }
    }

    let cur_info = declared_ver
        .as_deref()
        .and_then(|v| {
            let clean = v.trim().trim_start_matches(['^', '~', '=']);
            versions.iter().find(|it| it.vers == clean)
        })
        .or_else(|| {
            latest_ok
                .as_deref()
                .and_then(|v| versions.iter().find(|it| it.vers == v))
        });
    if let Some(info) = cur_info {
        if info.yanked {
            lines.push(StyledLine::styled("Status:    ⚠ yanked", "DiagnosticError"));
        }
        if !info.features.is_empty() {
            lines.push(StyledLine::empty());
            lines.push(StyledLine::styled("Features:", "Identifier"));
            for feat in info.features.keys().take(12) {
                lines.push(StyledLine::styled(format!("  - {feat}"), "Comment"));
            }
            if info.features.len() > 12 {
                lines.push(StyledLine::styled(
                    format!("  … ({} more)", info.features.len() - 12),
                    "Comment",
                ));
            }
        }
    }

    let vp = viewport_rect(lua)?;
    let max_w = usize::try_from((vp.width - 4).max(32)).unwrap_or(60);
    // safe: clamped to `32..=max_w`.
    let width = 52usize.clamp(32, max_w) as i64;
    let max_h = usize::try_from((vp.height - 4).max(5)).unwrap_or(20);
    // safe: clamped to `3..=max_h`.
    let height = lines.len().clamp(3, max_h) as i64;
    let rect = WinRect {
        row: ((vp.height - height) / 2).max(0),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    };

    let mut popup_opts = PopupOpts::default().with_title(title).focus(true);
    popup_opts.namespace = "nvim_core_crates_hover";
    let popup = Popup::open(lua, rect, popup_opts)?;
    popup.set_view(lua, &PaneView::from_lines(lines))?;
    let popup_c = popup.clone();
    let close = lua.create_function(move |lua, ()| popup_c.close(lua))?;
    for lhs in ["q", "<Esc>"] {
        popup.bind_keymap(lua, "n", lhs, close.clone())?;
    }
    Ok(())
}

pub fn sort_current(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let name = api.buf_get_name(buf).unwrap_or_default();
    if name.is_empty() || !index::is_cargo_toml(Path::new(&name)) {
        return Toast::warn(lua, "crates: current buffer is not a Cargo.toml");
    }
    drop(api);

    let changed = edit::sort_manifest_file(Path::new(&name)).map_err(LuaError::runtime)?;
    if !changed {
        return Toast::info(lua, "Dependencies are already sorted");
    }
    let _ = nvim::api(lua)?.cmd("checktime");
    rerender_open_manifests(lua)?;
    Toast::success(lua, "Sorted dependencies alphabetically")
}

fn bind_buf_keymaps(lua: &Lua, buf: i64) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let map_opts = lua.create_table_with_capacity(0, 4)?;
    map_opts.set("buffer", buf)?;
    map_opts.set("nowait", true)?;
    map_opts.set("silent", true)?;
    map_opts.set("desc", "Go to workspace dependency declaration")?;
    api.keymap_set(
        "n",
        "gd",
        lua.create_function(|lua, ()| goto_workspace_dep(lua))?,
        &map_opts,
    )?;
    map_opts.set("desc", "Show crate details")?;
    api.keymap_set(
        "n",
        "K",
        lua.create_function(|lua, ()| hover_crate(lua))?,
        &map_opts,
    )?;

    let imap_opts = lua.create_table_with_capacity(0, 3)?;
    imap_opts.set("buffer", buf)?;
    imap_opts.set("silent", true)?;
    imap_opts.set("desc", "Crates completion")?;
    api.keymap_set(
        "i",
        "<C-Space>",
        lua.create_function(|lua, ()| complete_at_cursor(lua))?,
        &imap_opts,
    )
}

fn resolve_upgrade_target(
    dep: &DeclaredDep,
    ws: &WorkspaceInfo,
    current_manifest: &Path,
) -> Option<UpgradeTarget> {
    if dep.is_path || dep.is_git {
        return None;
    }
    if dep.workspace {
        let root_path = ws.root_manifest.as_ref()?;
        let rd = ws.workspace_deps.get(&dep.alias)?;
        if rd.is_path || rd.is_git {
            return None;
        }
        let ver = rd.version.clone()?;
        return Some(UpgradeTarget {
            manifest: root_path.clone(),
            line: rd.line,
            package: rd.package.clone(),
            alias: rd.alias.clone(),
            current_ver: ver,
        });
    }
    let ver = dep.version.clone()?;
    Some(UpgradeTarget {
        manifest: current_manifest.to_path_buf(),
        line: dep.line,
        package: dep.package.clone(),
        alias: dep.alias.clone(),
        current_ver: ver,
    })
}

struct UpgradeTarget {
    manifest: PathBuf,
    line: usize,
    package: String,
    alias: String,
    current_ver: String,
}

fn rerender_open_manifests(lua: &Lua) -> LuaResult<()> {
    let bufs = nvim::api(lua)?.list_bufs()?;
    for buf in bufs {
        let _ = render_buffer(lua, buf);
    }
    Ok(())
}

pub fn upgrade_current(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let name = api.buf_get_name(buf).unwrap_or_default();
    if name.is_empty() || !index::is_cargo_toml(Path::new(&name)) {
        return api.notify_warn("crates: current buffer is not a Cargo.toml");
    }
    let cur_row = api.win_get_cursor(0)?.row.saturating_sub(1);
    let cur_line = usize::try_from(cur_row).unwrap_or(0);
    drop(api);

    let settings = CratesPlugin::settings(lua);
    let show_prerelease = settings.get(keys::SHOW_PRERELEASE);
    let hide_cooldown_hints = settings.get(keys::COOLDOWN_HIDE_IN_HINTS);
    let manifest_path = PathBuf::from(&name);
    let ws = load_workspace(&manifest_path);
    let ws_root = ws
        .root_manifest
        .as_deref()
        .and_then(Path::parent)
        .or_else(|| manifest_path.parent());
    let min_age_hints = if hide_cooldown_hints {
        index::read_min_publish_age(ws_root)
    } else {
        None
    };
    let Some(dep) = ws.file_deps.iter().find(|d| d.line == cur_line) else {
        return Toast::info(lua, "crates: cursor is not on a dependency line");
    };
    let Some(target) = resolve_upgrade_target(dep, &ws, &manifest_path) else {
        return Toast::info(lua, "crates: dependency has no upgradable version");
    };
    let versions = get_cached_versions(lua, &target.package);
    let Some(latest) = latest_version(&versions, show_prerelease, min_age_hints) else {
        return Toast::info(
            lua,
            &format!("crates: no version metadata found for '{}'", target.package),
        );
    };
    let kind = classify_upgrade(&target.current_ver, &versions, Some(&latest));
    if kind == UpgradeKind::UpToDate {
        return Toast::info(
            lua,
            &format!(
                "crates: '{}' is already up to date ({})",
                target.alias, target.current_ver
            ),
        );
    }

    let mut updates = HashMap::new();
    updates.insert(target.line, latest.clone());
    edit::apply_version_updates(&target.manifest, &updates).map_err(LuaError::runtime)?;
    let _ = nvim::api(lua)?.cmd("checktime");
    rerender_open_manifests(lua)?;
    Toast::success(
        lua,
        &format!(
            "Upgraded '{}' {} -> {}",
            target.alias, target.current_ver, latest
        ),
    )
}

pub fn upgrade_all(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let name = api.buf_get_name(buf).unwrap_or_default();
    if name.is_empty() || !index::is_cargo_toml(Path::new(&name)) {
        return Toast::warn(lua, "crates: current buffer is not a Cargo.toml");
    }
    drop(api);

    let settings = CratesPlugin::settings(lua);
    let show_prerelease = settings.get(keys::SHOW_PRERELEASE);
    let hide_cooldown_hints = settings.get(keys::COOLDOWN_HIDE_IN_HINTS);
    let manifest_path = PathBuf::from(&name);
    let ws = load_workspace(&manifest_path);
    let ws_root = ws
        .root_manifest
        .as_deref()
        .and_then(Path::parent)
        .or_else(|| manifest_path.parent());
    let min_age_hints = if hide_cooldown_hints {
        index::read_min_publish_age(ws_root)
    } else {
        None
    };
    let mut by_file: HashMap<PathBuf, HashMap<usize, String>> = HashMap::new();

    for dep in &ws.file_deps {
        let Some(target) = resolve_upgrade_target(dep, &ws, &manifest_path) else {
            continue;
        };
        let versions = get_cached_versions(lua, &target.package);
        let Some(latest) = latest_version(&versions, show_prerelease, min_age_hints) else {
            continue;
        };
        if classify_upgrade(&target.current_ver, &versions, Some(&latest))
            == UpgradeKind::Compatible
        {
            by_file
                .entry(target.manifest)
                .or_default()
                .insert(target.line, latest);
        }
    }

    let mut total_changed = 0usize;
    for (file, updates) in &by_file {
        total_changed += edit::apply_version_updates(file, updates).map_err(LuaError::runtime)?;
    }

    if total_changed == 0 {
        return Toast::info(lua, "All compatible dependencies are up to date");
    }
    let _ = nvim::api(lua)?.cmd("checktime");
    rerender_open_manifests(lua)?;
    Toast::success(
        lua,
        &format!("Upgraded {total_changed} compatible dependencies"),
    )
}

fn schedule_refresh_poll(
    lua: &Lua,
    rx: Rc<RefCell<mpsc::Receiver<FetchEvent>>>,
    toast: ToastHandle,
) -> LuaResult<()> {
    let cb = lua.create_function(move |lua, ()| {
        let mut updated_any = false;
        let mut finished: Option<(usize, usize)> = None;
        let mut disconnected = false;
        let mut last_progress: Option<(usize, usize, String)> = None;

        loop {
            match rx.borrow().try_recv() {
                Ok(FetchEvent::Progress {
                    done,
                    total,
                    pkg,
                    versions,
                }) => {
                    if let Some(vers) = versions {
                        nvim::state_mut::<CratesState>(lua)?
                            .index_cache
                            .insert(pkg.clone(), vers);
                        updated_any = true;
                    }
                    last_progress = Some((done, total, pkg));
                }
                Ok(FetchEvent::Done { updated, failed }) => {
                    finished = Some((updated, failed));
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }

        if updated_any {
            rerender_open_manifests(lua)?;
        }

        if let Some((updated, failed)) = finished {
            nvim::state_mut::<CratesState>(lua)?.fetching = false;
            let (msg, level) = if failed > 0 {
                (
                    format!("Refreshed {updated} crates ({failed} failed)"),
                    ToastLevel::Warn,
                )
            } else {
                (format!("✓ Refreshed {updated} crates"), ToastLevel::Success)
            };
            let _ = toast.finish(lua, &msg, level, 3000);
            return Ok(());
        }

        if disconnected {
            nvim::state_mut::<CratesState>(lua)?.fetching = false;
            let _ = toast.finish(
                lua,
                "Background refresh stopped unexpectedly",
                ToastLevel::Warn,
                3000,
            );
            return Ok(());
        }

        if let Some((done, total, pkg)) = last_progress {
            let bar = format_progress_bar(done, total, 14);
            let _ = toast.update(
                lua,
                &format!("{bar} {done}/{total} {pkg}"),
                ToastLevel::Info,
            );
        }
        schedule_refresh_poll(lua, Rc::clone(&rx), toast.clone())
    })?;
    nvim::api(lua)?.defer_fn(cb, POLL_INTERVAL_MS)
}

pub fn refresh_current(lua: &Lua) -> LuaResult<()> {
    let offline = CratesPlugin::settings(lua).get(keys::OFFLINE);
    nvim::state_mut::<CratesState>(lua)?.index_cache.clear();
    rerender_open_manifests(lua)?;

    if offline {
        return Toast::info(lua, "Refreshed local index hints (offline)");
    }
    if nvim::state_ref::<CratesState>(lua)?.fetching {
        return Toast::info(lua, "Background refresh already running…");
    }

    let Some(dir) = cache_dir(lua) else {
        return Toast::info(lua, "Refreshed local index hints");
    };

    let mut pkgs_set = HashSet::new();
    let bufs = nvim::api(lua)?.list_bufs()?;
    for buf in bufs {
        let name = nvim::api(lua)?.buf_get_name(buf).unwrap_or_default();
        if name.is_empty() || !index::is_cargo_toml(Path::new(&name)) {
            continue;
        }
        let ws = load_workspace(Path::new(&name));
        for dep in &ws.file_deps {
            if dep.is_path || dep.is_git {
                continue;
            }
            if dep.workspace {
                if let Some(rd) = ws.workspace_deps.get(&dep.alias) {
                    if !rd.is_path && !rd.is_git {
                        pkgs_set.insert(rd.package.clone());
                    }
                }
            } else {
                pkgs_set.insert(dep.package.clone());
            }
        }
    }

    if pkgs_set.is_empty() {
        return Toast::info(lua, "Refreshed local index hints");
    }

    let mut pkgs: Vec<String> = pkgs_set.into_iter().collect();
    pkgs.sort();
    let total = pkgs.len();
    nvim::state_mut::<CratesState>(lua)?.fetching = true;

    let bar = format_progress_bar(0, total, 14);
    let toast = Toast::show_handle(
        lua,
        &format!("{bar} 0/{total} starting…"),
        ToastOpts::default()
            .with_title("Crates Refresh")
            .with_level(ToastLevel::Info)
            .with_timeout_ms(0),
    )?;

    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut updated = 0usize;
        let mut failed = 0usize;
        for (idx, pkg) in pkgs.into_iter().enumerate() {
            let versions = match index::fetch_sparse_index(&dir, &pkg) {
                Ok(v) => {
                    updated += 1;
                    Some(v)
                }
                Err(_) => {
                    failed += 1;
                    None
                }
            };
            let _ = tx.send(FetchEvent::Progress {
                done: idx + 1,
                total,
                pkg,
                versions,
            });
        }
        let _ = tx.send(FetchEvent::Done { updated, failed });
    });

    schedule_refresh_poll(lua, Rc::new(RefCell::new(rx)), toast)
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<CratesState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let api = nvim::api(lua)?;
    let augroup = api.create_augroup(lua, "NvimCoreCrates", true)?;
    let opts = lua.create_table_with_capacity(0, 3)?;
    opts.set("group", augroup)?;
    opts.set("pattern", "Cargo.toml")?;
    opts.set(
        "callback",
        lua.create_function(|lua, ev: LuaTable| {
            if let Ok(Some(buf)) = ev.get::<Option<i64>>("buf") {
                let _ = bind_buf_keymaps(lua, buf);
                let _ = render_buffer(lua, buf);
            }
            Ok(())
        })?,
    )?;
    for event in ["BufEnter", "BufWritePost"] {
        api.create_autocmd(event, &opts)?;
    }

    let comp_opts = lua.create_table_with_capacity(0, 3)?;
    comp_opts.set("group", augroup)?;
    comp_opts.set("pattern", "Cargo.toml")?;
    comp_opts.set(
        "callback",
        lua.create_function(|lua, ()| complete_at_cursor(lua))?,
    )?;
    api.create_autocmd("TextChangedI", &comp_opts)?;

    let bufs = api.list_bufs()?;
    drop(api);
    for buf in bufs {
        let name = nvim::api(lua)?.buf_get_name(buf).unwrap_or_default();
        if !name.is_empty() && index::is_cargo_toml(Path::new(&name)) {
            let _ = bind_buf_keymaps(lua, buf);
            let _ = render_buffer(lua, buf);
        }
    }
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    tbl.set(
        "refresh",
        lua.create_function(|lua, ()| refresh_current(lua))?,
    )?;
    tbl.set(
        "upgrade",
        lua.create_function(|lua, ()| upgrade_current(lua))?,
    )?;
    tbl.set(
        "upgrade_all",
        lua.create_function(|lua, ()| upgrade_all(lua))?,
    )?;
    tbl.set("sort", lua.create_function(|lua, ()| sort_current(lua))?)?;
    tbl.set("hover", lua.create_function(|lua, ()| hover_crate(lua))?)?;
    tbl.set(
        "goto_workspace_dep",
        lua.create_function(|lua, ()| goto_workspace_dep(lua))?,
    )?;
    Ok(tbl)
}
