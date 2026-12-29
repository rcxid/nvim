//! Neovim theme applier, TOML loader, settings sync, and `:NvimCoreTheme` picker.

use std::{fs, path::PathBuf};

use mlua::prelude::*;
use nvim_core_types::theme::{HighlightStyle, ThemeSpec, parse_theme_toml, resolve_theme};
use nvim_sdk::{nvim, plugin::Plugin, settings};
use nvim_ui::components::{Menu, MenuOpts, Toast};

use crate::{ThemePlugin, builtin};

fn themes_dir(lua: &Lua) -> LuaResult<PathBuf> {
    let data = nvim::api(lua)?.stdpath("data")?;
    Ok(PathBuf::from(data).join("nvim_core").join("themes"))
}

fn available_theme_names(lua: &Lua) -> LuaResult<Vec<String>> {
    let mut names: Vec<String> = builtin::builtin_themes()
        .into_iter()
        .map(|t| t.name)
        .collect();
    let dir = themes_dir(lua)?;
    if let Ok(entries) = fs::read_dir(dir) {
        let mut custom = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("toml") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !names.iter().any(|n| n == stem) {
                        custom.push(stem.to_string());
                    }
                }
            }
        }
        custom.sort();
        names.extend(custom);
    }
    Ok(names)
}

fn load_theme(lua: &Lua, name: &str) -> Result<ThemeSpec, String> {
    if let Some(spec) = builtin::find_builtin(name) {
        return Ok(spec);
    }
    let dir = themes_dir(lua).map_err(|e| format!("failed to resolve themes dir: {e}"))?;
    let path = dir.join(format!("{name}.toml"));
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("theme '{name}' not found ({}): {e}", path.display()))?;
    let mut spec = parse_theme_toml(&raw)?;
    spec.name = name.to_string();
    Ok(spec)
}

fn style_to_lua(lua: &Lua, style: &HighlightStyle) -> LuaResult<LuaTable> {
    let tbl = lua.create_table_with_capacity(0, 8)?;
    if let Some(link) = &style.link {
        tbl.set("link", link.as_str())?;
        return Ok(tbl);
    }
    if let Some(fg) = &style.fg {
        tbl.set("fg", fg.as_str())?;
    }
    if let Some(bg) = &style.bg {
        tbl.set("bg", bg.as_str())?;
    }
    if let Some(sp) = &style.sp {
        tbl.set("sp", sp.as_str())?;
    }
    if let Some(v) = style.bold {
        tbl.set("bold", v)?;
    }
    if let Some(v) = style.italic {
        tbl.set("italic", v)?;
    }
    if let Some(v) = style.underline {
        tbl.set("underline", v)?;
    }
    if let Some(v) = style.undercurl {
        tbl.set("undercurl", v)?;
    }
    if let Some(v) = style.reverse {
        tbl.set("reverse", v)?;
    }
    if let Some(v) = style.nocombine {
        tbl.set("nocombine", v)?;
    }
    Ok(tbl)
}

pub fn apply_spec(lua: &Lua, spec: &ThemeSpec) -> LuaResult<()> {
    let resolved = resolve_theme(spec);
    let api = nvim::api(lua)?;
    let _ = api.cmd("highlight clear");
    let _ = api.cmd("if exists('syntax_on') | syntax reset | endif");
    api.set_global_option(lua, "termguicolors", true)?;
    api.set_global_option(lua, "background", resolved.background)?;
    let _ = api.set_global_var("colors_name", resolved.name.as_str());
    for (idx, color) in resolved.terminal_colors.iter().enumerate() {
        let key = format!("terminal_color_{idx}");
        let _ = api.set_global_var(&key, color.as_str());
    }
    for entry in &resolved.highlights {
        let tbl = style_to_lua(lua, &entry.style)?;
        let _ = api.set_hl(0, &entry.group, &tbl);
    }
    // Notify plugins (dock, tabline, tree, ...) to re-apply their derived highlight groups.
    let _ = api.cmd(&format!(
        "silent! doautocmd <nomodeline> ColorScheme {}",
        resolved.name
    ));
    let _ = api.cmd("silent! redrawtabline");
    let _ = api.cmd("silent! redrawstatus");
    Ok(())
}

fn sync_enum_options(lua: &Lua) -> LuaResult<Vec<String>> {
    let names = available_theme_names(lua)?;
    settings::register_options(lua, crate::PLUGIN_ID, crate::keys::NAME.key, names.clone())?;
    Ok(names)
}

pub fn use_theme(lua: &Lua, name: &str, save: bool) -> LuaResult<bool> {
    let spec = match load_theme(lua, name) {
        Ok(s) => s,
        Err(err) => {
            Toast::error(lua, &err)?;
            return Ok(false);
        }
    };
    apply_spec(lua, &spec)?;
    if save {
        ThemePlugin::settings(lua).set(crate::keys::NAME, spec.name.clone(), true)?;
    }
    Ok(true)
}

pub fn setup_inner(lua: &Lua) -> LuaResult<()> {
    let _ = sync_enum_options(lua)?;
    let name = ThemePlugin::settings(lua).get(crate::keys::NAME);
    if !use_theme(lua, &name, false)? {
        // Fall back to default built-in if a previously saved custom theme was removed.
        let _ = use_theme(lua, "killer_queen", false)?;
    }
    Ok(())
}

pub fn cmd_theme(lua: &Lua, arg: Option<String>) -> LuaResult<()> {
    let _ = sync_enum_options(lua)?;
    if let Some(raw) = arg {
        let name = raw.trim();
        if !name.is_empty() {
            if use_theme(lua, name, true)? {
                Toast::success(lua, &format!("Theme -> {name}"))?;
            }
            return Ok(());
        }
    }

    let names = available_theme_names(lua)?;
    let current = ThemePlugin::settings(lua).get(crate::keys::NAME);
    let on_choice = lua.create_function(|lua, choice: String| {
        if use_theme(lua, &choice, true)? {
            Toast::success(lua, &format!("Theme -> {choice}"))?;
        }
        Ok(())
    })?;
    let _ = Menu::select(
        lua,
        names,
        Some(current.as_str()),
        MenuOpts::default().with_title("Colorscheme"),
        on_choice,
    )?;
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    tbl.set(
        "use",
        lua.create_function(|lua, name: String| use_theme(lua, &name, false))?,
    )?;
    tbl.set(
        "list",
        lua.create_function(|lua, ()| {
            let names = available_theme_names(lua)?;
            lua.create_sequence_from(names)
        })?,
    )?;
    tbl.set(
        "reload",
        lua.create_function(|lua, ()| {
            let name = ThemePlugin::settings(lua).get(crate::keys::NAME);
            use_theme(lua, &name, false)
        })?,
    )?;
    tbl.set(
        "themes_dir",
        lua.create_function(|lua, ()| Ok(themes_dir(lua)?.to_string_lossy().to_string()))?,
    )?;
    Ok(tbl)
}
