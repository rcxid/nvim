//! Neovim `extmark` virtual text hints and `gd` workspace jump for `Cargo.toml`.

use std::{collections::HashMap, path::Path};

use mlua::prelude::*;
use nvim_sdk::{nvim, plugin::Plugin};

use crate::{
    CratesPlugin,
    completion::{
        CompletionKind, detect_completion, feature_candidates, option_candidates,
        version_candidates,
    },
    config::keys,
    index::{self, CrateVersionInfo, UpgradeKind, classify_upgrade, latest_version},
    workspace::{DeclaredDep, WorkspaceInfo, load_workspace},
};

#[derive(Default)]
struct CratesState {
    ns: Option<i64>,
    setup_done: bool,
    index_cache: HashMap<String, Vec<CrateVersionInfo>>,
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
    let versions = index::read_local_index(pkg);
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
    let latest = latest_version(&versions, show_prerelease);
    let kind = classify_upgrade(&cur_ver, &versions, latest.as_deref());

    let hint = match kind {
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
    Some(hint)
}

fn render_buffer(lua: &Lua, buf: i64) -> LuaResult<()> {
    let settings = CratesPlugin::settings(lua);
    let enabled = settings.get(keys::ENABLED);
    let show_prerelease = settings.get(keys::SHOW_PRERELEASE);
    let workspace_hints = settings.get(keys::WORKSPACE_HINTS);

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
    let api = nvim::api(lua)?;
    for dep in &ws.file_deps {
        let row = i64::try_from(dep.line).unwrap_or(-1);
        if row < 0 || row >= line_count {
            continue;
        }
        let Some(hint) = build_hint(lua, dep, &ws, show_prerelease, workspace_hints) else {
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
            let pkg = if package == alias {
                let ws = load_workspace(Path::new(&name));
                ws.workspace_deps
                    .get(&alias)
                    .map(|d| d.package.clone())
                    .unwrap_or(package)
            } else {
                package
            };
            let versions = get_cached_versions(lua, &pkg);
            version_candidates(&versions, &prefix, show_prerelease)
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

pub fn refresh_current(lua: &Lua) -> LuaResult<()> {
    nvim::state_mut::<CratesState>(lua)?.index_cache.clear();
    let bufs = nvim::api(lua)?.list_bufs()?;
    for buf in bufs {
        let _ = render_buffer(lua, buf);
    }
    nvim::api(lua)?.notify_info("crates: refreshed local index hints")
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
        "goto_workspace_dep",
        lua.create_function(|lua, ()| goto_workspace_dep(lua))?,
    )?;
    Ok(tbl)
}
