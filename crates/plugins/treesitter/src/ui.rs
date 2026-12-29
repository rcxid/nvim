//! Neovim integration for built-in `vim.treesitter` lifecycle, toggle, and status commands.

use std::{
    cell::RefCell,
    collections::HashSet,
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
        Menu, MenuOpts, Popup, PopupOpts, Toast,
        popup::{hide_cursor, restore_cursor},
        viewport_rect,
    },
    layout::WinRect,
    renderer::PaneView,
};

use crate::{
    TreesitterPlugin,
    config::keys,
    installer::{self, InstallResult},
    registry::{PARSERS, find_parser},
};

const POLL_INTERVAL_MS: u64 = 150;

#[derive(Default)]
struct TreesitterState {
    setup_done: bool,
    installing: HashSet<&'static str>,
}

fn data_dir(lua: &Lua) -> LuaResult<String> {
    let base = nvim::api(lua)?.stdpath("data")?;
    Ok(Path::new(&base)
        .join("nvim_core")
        .to_string_lossy()
        .to_string())
}

fn should_enable_lang(enabled: bool, languages: &[String], lang: &str) -> bool {
    if !enabled {
        return false;
    }
    languages.is_empty() || languages.iter().any(|l| l == lang)
}

fn resolve_buf_lang(lua: &Lua, buf: i64) -> LuaResult<Option<String>> {
    let api = nvim::api(lua)?;
    let ft = api.get_buf_option_str(lua, buf, "filetype")?;
    if ft.is_empty() {
        return Ok(None);
    }
    Ok(api.treesitter_get_lang(&ft)?.or(Some(ft)))
}

fn apply_folding(lua: &Lua, buf: i64, enabled: bool) -> LuaResult<()> {
    if !enabled {
        return Ok(());
    }
    let api = nvim::api(lua)?;
    for win in api.list_wins()? {
        if api.win_get_buf(win).ok() == Some(buf) {
            let _ = api.set_win_option(lua, win, "foldmethod", "expr");
            let _ = api.set_win_option(lua, win, "foldexpr", "v:lua.vim.treesitter.foldexpr()");
        }
    }
    Ok(())
}

fn start_for_buf(lua: &Lua, buf: i64) -> LuaResult<bool> {
    let settings = TreesitterPlugin::settings(lua);
    let enabled = settings.get(keys::ENABLED);
    let languages = settings.get(keys::LANGUAGES);
    let fold = settings.get(keys::FOLD);

    let Some(lang) = resolve_buf_lang(lua, buf)? else {
        return Ok(false);
    };
    if !should_enable_lang(enabled, &languages, &lang) {
        return Ok(false);
    }
    let api = nvim::api(lua)?;
    if !api.treesitter_lang_installed(&lang) {
        return Ok(false);
    }
    if api.treesitter_start(buf, &lang).is_ok() {
        apply_folding(lua, buf, fold)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn toggle_current(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    if api.treesitter_is_active(buf) {
        api.treesitter_stop(buf)?;
        return api.notify_info("treesitter: stopped for current buffer");
    }

    drop(api);
    let Some(lang) = resolve_buf_lang(lua, buf)? else {
        return nvim::api(lua)?.notify_warn("treesitter: current buffer has no filetype");
    };
    let api = nvim::api(lua)?;
    if !api.treesitter_lang_installed(&lang) {
        return api.notify_warn(&format!(
            "treesitter: parser '{lang}' is not installed (run :NvimCoreTreesitterStatus)"
        ));
    }
    api.treesitter_start(buf, &lang)?;
    api.notify_info(&format!("treesitter: started '{lang}' for current buffer"))
}

pub fn status(lua: &Lua) -> LuaResult<()> {
    let api = nvim::api(lua)?;
    let buf = api.get_current_buf()?;
    let active = api.treesitter_is_active(buf);
    let ft = api.get_buf_option_str(lua, buf, "filetype")?;
    let lang = if ft.is_empty() {
        None
    } else {
        api.treesitter_get_lang(&ft)?.or(Some(ft.clone()))
    };
    let dir = data_dir(lua)?;

    let mut installed_count = 0usize;
    let mut parser_states = Vec::with_capacity(PARSERS.len());
    for spec in PARSERS {
        let ok = api.treesitter_lang_installed(spec.lang);
        if ok {
            installed_count += 1;
        }
        parser_states.push((spec.lang, ok));
    }

    let cur_lang_installed = lang
        .as_deref()
        .map(|l| api.treesitter_lang_installed(l))
        .unwrap_or(false);
    drop(api);

    let width: usize = 60;
    let mut lines = Vec::new();

    // Buffer summary line
    let mut buf_line = StyledLine::plain(" ").push_styled("Buffer   ", "Comment");
    match &lang {
        Some(l) => {
            buf_line = buf_line
                .push_styled(l, "Title")
                .push_plain("  ")
                .push_styled(
                    if cur_lang_installed {
                        "● installed"
                    } else {
                        "○ missing"
                    },
                    if cur_lang_installed {
                        "DiagnosticOk"
                    } else {
                        "DiagnosticWarn"
                    },
                )
                .push_plain("  ")
                .push_styled(
                    if active { "active" } else { "inactive" },
                    if active { "Special" } else { "Comment" },
                );
        }
        None => {
            buf_line = buf_line.push_styled("(no filetype)", "Comment");
        }
    }
    lines.push(buf_line);
    lines.push(
        StyledLine::plain(" ")
            .push_styled("Data dir ", "Comment")
            .push_styled(dir, "Normal"),
    );
    lines.push(StyledLine::styled("─".repeat(width), "FloatBorder"));

    // Two-column parser grid
    let col_w = (width.saturating_sub(2)) / 2;
    for chunk in parser_states.chunks(2) {
        let mut line = StyledLine::plain(" ");
        for (name, ok) in chunk {
            let icon = if *ok { "● " } else { "○ " };
            let hl = if *ok {
                "DiagnosticOk"
            } else {
                "DiagnosticWarn"
            };
            let label = if *ok { "ok" } else { "missing" };
            let used = 2 + name.chars().count() + 2 + label.chars().count();
            let pad = col_w.saturating_sub(used);
            line = line
                .push_styled(icon, hl)
                .push_styled(*name, "Normal")
                .push_plain("  ")
                .push_styled(label, if *ok { "Comment" } else { "DiagnosticWarn" });
            if pad > 0 {
                line = line.push_plain(" ".repeat(pad));
            }
        }
        lines.push(line);
    }

    lines.push(StyledLine::styled("─".repeat(width), "FloatBorder"));
    let summary = format!(" {installed_count}/{} installed", PARSERS.len());
    let hints = "i install  q esc ";
    let gap = width
        .saturating_sub(summary.chars().count() + hints.chars().count())
        .max(1);
    lines.push(
        StyledLine::empty()
            .push_styled(summary, "Special")
            .push_plain(" ".repeat(gap))
            .push_styled(hints, "Comment"),
    );

    let vp = viewport_rect(lua)?;
    let win_w = i64::try_from(width)
        .unwrap_or(60)
        .min((vp.width - 4).max(40));
    let win_h = i64::try_from(lines.len())
        .unwrap_or(10)
        .clamp(4, (vp.height - 6).max(6));
    let rect = WinRect {
        row: ((vp.height - win_h) / 2).max(1),
        col: ((vp.width - win_w) / 2).max(0),
        width: win_w,
        height: win_h,
    };

    let saved_cursor = hide_cursor(lua).ok().flatten();
    let closed = Rc::new(RefCell::new(false));
    let mut opts = PopupOpts::default()
        .with_title("Treesitter Status")
        .focus(true);
    opts.namespace = "nvim_core_treesitter_status";
    let popup = Popup::open(lua, rect, opts)?;
    popup.set_view(lua, &PaneView::from_lines(lines))?;

    let close_fn = {
        let p = popup.clone();
        let c = Rc::clone(&closed);
        let sc = saved_cursor.clone();
        move |lua: &Lua| -> LuaResult<()> {
            if *c.borrow() {
                return Ok(());
            }
            *c.borrow_mut() = true;
            restore_cursor(lua, &sc);
            p.close(lua)
        }
    };

    for lhs in ["q", "<Esc>"] {
        let cb = close_fn.clone();
        popup.bind_keymap(lua, "n", lhs, lua.create_function(move |lua, ()| cb(lua))?)?;
    }
    {
        let cb = close_fn.clone();
        popup.bind_keymap(
            lua,
            "n",
            "i",
            lua.create_function(move |lua, ()| {
                cb(lua)?;
                install_interactive(lua)
            })?,
        )?;
    }

    let api = nvim::api(lua)?;
    let group = api.create_augroup(lua, "NvimCoreTreesitterStatus", true)?;
    let leave_opts = lua.create_table_with_capacity(0, 4)?;
    leave_opts.set("group", group)?;
    leave_opts.set("buffer", popup.buf)?;
    leave_opts.set("once", true)?;
    leave_opts.set(
        "callback",
        lua.create_function(move |lua, ()| close_fn(lua))?,
    )?;
    api.create_autocmd("BufLeave", &leave_opts)?;
    Ok(())
}

fn finish_install(
    lua: &Lua,
    lang: &'static str,
    outcome: Result<InstallResult, String>,
) -> LuaResult<()> {
    nvim::state_mut::<TreesitterState>(lua)?
        .installing
        .remove(lang);
    match outcome {
        Ok(res) => {
            if let Ok(bufs) = nvim::api(lua).and_then(|api| api.list_bufs()) {
                for buf in bufs {
                    if resolve_buf_lang(lua, buf).ok().flatten().as_deref() == Some(lang) {
                        let _ = start_for_buf(lua, buf);
                    }
                }
            }
            let _ = Toast::success(
                lua,
                &format!(
                    "treesitter: installed '{}' ({} queries)",
                    res.lang, res.query_count
                ),
            );
        }
        Err(err) => {
            let _ = Toast::error(
                lua,
                &format!("treesitter: failed to install '{lang}': {err}"),
            );
        }
    }
    Ok(())
}

fn schedule_poll(
    lua: &Lua,
    lang: &'static str,
    rx: Rc<RefCell<mpsc::Receiver<Result<InstallResult, String>>>>,
) -> LuaResult<()> {
    let cb = lua.create_function(move |lua, ()| {
        let state = rx.borrow().try_recv();
        match state {
            Ok(outcome) => finish_install(lua, lang, outcome),
            Err(TryRecvError::Empty) => schedule_poll(lua, lang, Rc::clone(&rx)),
            Err(TryRecvError::Disconnected) => finish_install(
                lua,
                lang,
                Err("installer worker terminated unexpectedly".into()),
            ),
        }
    })?;
    nvim::api(lua)?.defer_fn(cb, POLL_INTERVAL_MS)
}

pub fn install_lang(lua: &Lua, lang: &str) -> LuaResult<()> {
    let Some(spec) = find_parser(lang) else {
        let supported: Vec<&str> = PARSERS.iter().map(|p| p.lang).collect();
        return Toast::warn(
            lua,
            &format!(
                "treesitter: unknown parser '{lang}'. Curated: {}",
                supported.join(", ")
            ),
        );
    };

    {
        let mut st = nvim::state_mut::<TreesitterState>(lua)?;
        if !st.installing.insert(spec.lang) {
            drop(st);
            return Toast::info(
                lua,
                &format!("treesitter: '{}' is already installing...", spec.lang),
            );
        }
    }

    let dir = data_dir(lua)?;
    nvim::api(lua)?.rtp_prepend(&dir)?;
    let _ = Toast::info(
        lua,
        &format!("treesitter: installing '{}' in background...", spec.lang),
    );

    let (tx, rx) = mpsc::channel();
    let dir_path = PathBuf::from(dir);
    thread::spawn(move || {
        let res = installer::install_parser(spec, &dir_path).map_err(|err| format!("{err:#}"));
        let _ = tx.send(res);
    });

    schedule_poll(lua, spec.lang, Rc::new(RefCell::new(rx)))
}

pub fn install_interactive(lua: &Lua) -> LuaResult<()> {
    let installing = nvim::state_ref::<TreesitterState>(lua)?.installing.clone();
    let api = nvim::api(lua)?;
    let items: Vec<String> = PARSERS
        .iter()
        .map(|spec| {
            let state = if installing.contains(spec.lang) {
                "installing"
            } else if api.treesitter_lang_installed(spec.lang) {
                "installed"
            } else {
                "missing"
            };
            format!("{:<12} [{state}]", spec.lang)
        })
        .collect();
    drop(api);

    let on_choice = lua.create_function(|lua, choice: String| {
        if let Some(lang) = choice.split_whitespace().next() {
            install_lang(lua, lang)?;
        }
        Ok(())
    })?;
    let _ = Menu::select(
        lua,
        items,
        None,
        MenuOpts::default().with_title("Install Tree-sitter Parser"),
        on_choice,
    )?;
    Ok(())
}

fn setup_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<TreesitterState>(lua)?;
        if st.setup_done {
            return Ok(());
        }
        st.setup_done = true;
    }

    let dir = data_dir(lua)?;
    let api = nvim::api(lua)?;
    api.rtp_prepend(&dir)?;

    let augroup = api.create_augroup(lua, "NvimCoreTreesitter", true)?;
    let ft_opts = lua.create_table_with_capacity(0, 2)?;
    ft_opts.set("group", augroup)?;
    ft_opts.set(
        "callback",
        lua.create_function(|lua, ev: LuaTable| {
            let buf: Option<i64> = ev.get("buf")?;
            if let Some(bufnr) = buf {
                let _ = start_for_buf(lua, bufnr);
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("FileType", &ft_opts)?;

    let bufs = api.list_bufs()?;
    drop(api);
    for buf in bufs {
        let _ = start_for_buf(lua, buf);
    }
    crate::context::setup(lua)?;
    Ok(())
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("setup", lua.create_function(|lua, ()| setup_inner(lua))?)?;
    tbl.set(
        "toggle",
        lua.create_function(|lua, ()| toggle_current(lua))?,
    )?;
    tbl.set("status", lua.create_function(|lua, ()| status(lua))?)?;
    tbl.set(
        "install",
        lua.create_function(|lua, lang: Option<String>| match lang {
            Some(l) if !l.trim().is_empty() => install_lang(lua, l.trim()),
            _ => install_interactive(lua),
        })?,
    )?;
    Ok(tbl)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_enable_lang_respects_enabled_and_allowlist() {
        assert!(!should_enable_lang(false, &[], "rust"));
        assert!(should_enable_lang(true, &[], "rust"));
        let allow = vec!["rust".to_string(), "lua".to_string()];
        assert!(should_enable_lang(true, &allow, "rust"));
        assert!(!should_enable_lang(true, &allow, "python"));
    }
}
