//! Right-side `PanelSlot::Right` UI for the `agent` plugin.

use std::sync::mpsc::TryRecvError;

use mlua::prelude::*;
use nvim_sdk::{
    nvim,
    panel::{self, PanelEntry, PanelSlot},
    plugin::Plugin,
};
use nvim_ui::components::{Input, InputOpts, Menu, MenuOpts, Toast};

use crate::{
    AgentPlugin,
    backend::{AgentJob, cli},
    config::keys,
    context,
    protocol::{AgentEvent, AgentMessage, AgentRole, render_transcript},
};

const POLL_INTERVAL_MS: u64 = 100;

struct AgentState {
    win: Option<i64>,
    buf: Option<i64>,
    messages: Vec<AgentMessage>,
    active_job: Option<AgentJob>,
    status: String,
    polling: bool,
}

impl Default for AgentState {
    fn default() -> Self {
        Self {
            win: None,
            buf: None,
            messages: Vec::new(),
            active_job: None,
            status: "idle".to_string(),
            polling: false,
        }
    }
}

fn effective_width(lua: &Lua) -> i64 {
    AgentPlugin::settings(lua)
        .get(keys::PANEL_WIDTH)
        .clamp(32, 100)
}

fn backend_label(lua: &Lua) -> String {
    let settings = AgentPlugin::settings(lua);
    let backend = settings.get(keys::BACKEND);
    if backend == "http" {
        let model = settings.get(keys::MODEL);
        if model.is_empty() {
            "http (unconfigured)".to_string()
        } else {
            format!("http: {model}")
        }
    } else {
        let preset = settings.get(keys::CLI_PRESET);
        let cmd = cli::resolve_preset_cmd(&preset, &settings.get(keys::CLI_CMD));
        let prog = cmd.split_whitespace().next().unwrap_or("cli");
        format!("cli: {prog}")
    }
}

fn is_open_inner(lua: &Lua) -> LuaResult<bool> {
    let win = nvim::state_ref::<AgentState>(lua)?.win;
    let Some(w) = win else {
        return Ok(false);
    };
    nvim::api(lua)?.win_is_valid(w)
}

fn render_panel(lua: &Lua) -> LuaResult<()> {
    let (buf, lines, follow_tail) = {
        let st = nvim::state_ref::<AgentState>(lua)?;
        let Some(buf) = st.buf else {
            return Ok(());
        };
        let label = backend_label(lua);
        let lines = render_transcript(&st.messages, &st.status, &label);
        let follow = st.active_job.is_some();
        (buf, lines, follow)
    };
    let api = nvim::api(lua)?;
    if !api.buf_is_valid(buf).unwrap_or(false) {
        return Ok(());
    }
    let line_count = i64::try_from(lines.len()).unwrap_or(1).max(1);
    api.set_buf_option(lua, buf, "modifiable", true)?;
    api.buf_set_lines(buf, 0, -1, false, lines)?;
    api.set_buf_option(lua, buf, "modifiable", false)?;
    api.set_buf_option(lua, buf, "modified", false)?;

    if follow_tail {
        if let Some(win) = nvim::state_ref::<AgentState>(lua)?.win {
            if api.win_is_valid(win).unwrap_or(false) {
                let _ = api.win_set_cursor(lua, win, line_count, 0);
            }
        }
    }
    Ok(())
}

fn close_inner(lua: &Lua) -> LuaResult<()> {
    let win = {
        let mut st = nvim::state_mut::<AgentState>(lua)?;
        st.win.take()
    };
    if let Some(w) = win {
        let api = nvim::api(lua)?;
        if api.win_is_valid(w).unwrap_or(false) {
            let _ = api.win_close(w, true);
        }
    }
    panel::unregister(lua, crate::PLUGIN_ID)?;
    let _ = nvim::api(lua)?.cmd("redrawtabline");
    Ok(())
}

fn open_inner(lua: &Lua) -> LuaResult<()> {
    if is_open_inner(lua)? {
        if let Some(win) = nvim::state_ref::<AgentState>(lua)?.win {
            let _ = nvim::api(lua)?.set_current_win(win);
        }
        return Ok(());
    }

    let width = effective_width(lua);
    let existing_buf = nvim::state_ref::<AgentState>(lua)?.buf;
    let api = nvim::api(lua)?;

    let prev_win = api.get_current_win().ok();
    api.cmd(&format!("botright {width}vnew"))?;
    let win = api.get_current_win()?;

    let buf = match existing_buf.filter(|&b| api.buf_is_valid(b).unwrap_or(false)) {
        Some(b) => {
            let scratch = api.win_get_buf(win)?;
            api.win_set_buf(win, b)?;
            if scratch != b {
                let del_opts = lua.create_table_with_capacity(0, 1)?;
                del_opts.set("force", true)?;
                let _ = api.buf_delete(scratch, &del_opts);
            }
            b
        }
        None => {
            let b = api.win_get_buf(win)?;
            api.set_buf_option(lua, b, "buftype", "nofile")?;
            api.set_buf_option(lua, b, "bufhidden", "hide")?;
            api.set_buf_option(lua, b, "swapfile", false)?;
            api.set_buf_option(lua, b, "buflisted", false)?;
            api.set_buf_option(lua, b, "filetype", "markdown")?;
            api.set_buf_option(lua, b, "modifiable", false)?;
            b
        }
    };

    api.set_win_option(lua, win, "number", false)?;
    api.set_win_option(lua, win, "relativenumber", false)?;
    api.set_win_option(lua, win, "signcolumn", "no")?;
    api.set_win_option(lua, win, "wrap", true)?;
    api.set_win_option(lua, win, "linebreak", true)?;
    api.set_win_option(lua, win, "winfixwidth", true)?;

    let map_opts = lua.create_table_with_capacity(0, 3)?;
    map_opts.set("buffer", buf)?;
    map_opts.set("nowait", true)?;
    map_opts.set("silent", true)?;
    api.keymap_set(
        "n",
        "q",
        lua.create_function(|lua, ()| close_inner(lua))?,
        &map_opts,
    )?;
    api.keymap_set(
        "n",
        "a",
        lua.create_function(|lua, ()| ask_interactive(lua, None))?,
        &map_opts,
    )?;
    api.keymap_set(
        "n",
        "s",
        lua.create_function(|lua, ()| stop_inner(lua))?,
        &map_opts,
    )?;
    api.keymap_set(
        "n",
        "c",
        lua.create_function(|lua, ()| clear_inner(lua))?,
        &map_opts,
    )?;

    let augroup = api.create_augroup(lua, "NvimCoreAgentWin", true)?;
    let close_opts = lua.create_table_with_capacity(0, 3)?;
    close_opts.set("group", augroup)?;
    close_opts.set("buffer", buf)?;
    close_opts.set(
        "callback",
        lua.create_function(move |lua, ev: LuaTable| {
            let matched: Option<String> = ev.get("match")?;
            if matched.and_then(|s| s.parse::<i64>().ok()) == Some(win) {
                nvim::state_mut::<AgentState>(lua)?.win = None;
                let _ = nvim::api(lua)?.del_augroup_by_id(augroup);
                panel::unregister(lua, crate::PLUGIN_ID)?;
            }
            Ok(())
        })?,
    )?;
    api.create_autocmd("WinClosed", &close_opts)?;

    {
        let mut st = nvim::state_mut::<AgentState>(lua)?;
        st.win = Some(win);
        st.buf = Some(buf);
    }
    panel::register(
        lua,
        PanelEntry {
            slot: PanelSlot::Right,
            id: crate::PLUGIN_ID,
            title: " Agent",
            win,
            buf,
            fixed_size: width,
        },
    )?;

    render_panel(lua)?;
    if let Some(prev) = prev_win {
        if api.win_is_valid(prev).unwrap_or(false) && prev != win {
            let _ = api.set_current_win(prev);
        }
    }
    let _ = api.cmd("redrawtabline");
    Ok(())
}

pub fn toggle(lua: &Lua) -> LuaResult<()> {
    if is_open_inner(lua)? {
        close_inner(lua)
    } else {
        open_inner(lua)
    }
}

fn schedule_poll(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<AgentState>(lua)?;
        if st.polling || st.active_job.is_none() {
            return Ok(());
        }
        st.polling = true;
    }

    let cb = lua.create_function(|lua, ()| {
        let mut dirty = false;
        let mut finished: Option<Result<&'static str, String>> = None;
        let keep_polling;

        {
            let mut st = nvim::state_mut::<AgentState>(lua)?;
            let mut events = Vec::new();
            let mut disconnected = false;
            if let Some(job) = st.active_job.as_ref() {
                loop {
                    match job.rx.try_recv() {
                        Ok(ev) => events.push(ev),
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            disconnected = true;
                            break;
                        }
                    }
                }
            }

            for ev in events {
                match ev {
                    AgentEvent::Delta(chunk) => {
                        if let Some(last) = st.messages.last_mut() {
                            if last.role == AgentRole::Assistant {
                                last.content.push_str(&chunk);
                                dirty = true;
                            }
                        }
                    }
                    AgentEvent::Done => {
                        st.active_job = None;
                        st.status = "idle".to_string();
                        dirty = true;
                        finished = Some(Ok("done"));
                    }
                    AgentEvent::Cancelled => {
                        st.active_job = None;
                        st.status = "cancelled".to_string();
                        dirty = true;
                        finished = Some(Ok("cancelled"));
                    }
                    AgentEvent::Error(err) => {
                        st.active_job = None;
                        st.status = "error".to_string();
                        if let Some(last) = st.messages.last_mut() {
                            if last.role == AgentRole::Assistant && last.content.is_empty() {
                                last.content = format!("_Error: {err}_");
                            }
                        }
                        dirty = true;
                        finished = Some(Err(err));
                    }
                }
            }

            if disconnected && st.active_job.is_some() {
                st.active_job = None;
                st.status = "idle".to_string();
                dirty = true;
            }
            keep_polling = st.active_job.is_some();
            st.polling = false;
        }

        if dirty {
            render_panel(lua)?;
        }
        if let Some(res) = finished {
            match res {
                Ok("cancelled") => {
                    let _ = Toast::info(lua, "agent: cancelled");
                }
                Ok(_) => {}
                Err(err) => {
                    let _ = Toast::error(lua, &format!("agent: {err}"));
                }
            }
        }
        if keep_polling {
            schedule_poll(lua)?;
        }
        Ok(())
    })?;
    nvim::api(lua)?.defer_fn(cb, POLL_INTERVAL_MS)
}

pub fn ask_with_prompt(lua: &Lua, prompt: &str, line_range: Option<(i64, i64)>) -> LuaResult<()> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    if nvim::state_ref::<AgentState>(lua)?.active_job.is_some() {
        return Toast::warn(
            lua,
            "agent: a task is already running (use :NvimCoreAgentStop)",
        );
    }

    let settings = AgentPlugin::settings(lua);
    let backend = settings.get(keys::BACKEND);
    if backend != "cli" {
        return Toast::warn(
            lua,
            "agent: http backend is planned for M3; switch `agent.backend` to `cli`",
        );
    }
    let preset = settings.get(keys::CLI_PRESET);
    let cli_cmd = cli::resolve_preset_cmd(&preset, &settings.get(keys::CLI_CMD));
    let ctx = context::collect_editor_context(lua, line_range)?;
    if ctx.skipped_sensitive {
        let _ = Toast::warn(lua, "agent: skipped sensitive file context");
    }
    let history = nvim::state_ref::<AgentState>(lua)?.messages.clone();
    let full_prompt = context::compose_prompt_with_history(trimmed, &ctx, &history);
    let cwd = nvim::api(lua)?.getcwd().ok();

    open_inner(lua)?;
    let job = cli::spawn_cli_job(&cli_cmd, full_prompt, cwd);
    {
        let mut st = nvim::state_mut::<AgentState>(lua)?;
        st.messages
            .push(AgentMessage::new(AgentRole::User, trimmed));
        st.messages
            .push(AgentMessage::new(AgentRole::Assistant, String::new()));
        st.status = "thinking".to_string();
        st.active_job = Some(job);
    }
    render_panel(lua)?;
    schedule_poll(lua)
}

pub fn ask_interactive(lua: &Lua, line_range: Option<(i64, i64)>) -> LuaResult<()> {
    let cb =
        lua.create_function(move |lua, input: String| ask_with_prompt(lua, &input, line_range))?;
    let _ = Input::prompt(lua, InputOpts::default().with_title("Ask Agent"), cb)?;
    Ok(())
}

pub fn select_preset(lua: &Lua) -> LuaResult<()> {
    let current = AgentPlugin::settings(lua).get(keys::CLI_PRESET);
    let presets = vec![
        "codex".to_string(),
        "gemini".to_string(),
        "custom".to_string(),
    ];
    let on_choice = lua.create_function(|lua, choice: String| {
        AgentPlugin::settings(lua).set(keys::CLI_PRESET, choice.clone(), true)?;
        let _ = render_panel(lua);
        Toast::success(lua, &format!("Agent CLI preset -> {choice}"))
    })?;
    let _ = Menu::select(
        lua,
        presets,
        Some(current.as_str()),
        MenuOpts::default().with_title("Agent CLI Preset"),
        on_choice,
    )?;
    Ok(())
}

pub fn stop_inner(lua: &Lua) -> LuaResult<()> {
    let cancelled = {
        let mut st = nvim::state_mut::<AgentState>(lua)?;
        if let Some(job) = st.active_job.as_ref() {
            job.cancel();
            st.status = "stopping…".to_string();
            true
        } else {
            false
        }
    };
    if cancelled {
        render_panel(lua)?;
        Toast::info(lua, "agent: stopping current task…")
    } else {
        Toast::info(lua, "agent: no active task")
    }
}

pub fn clear_inner(lua: &Lua) -> LuaResult<()> {
    {
        let mut st = nvim::state_mut::<AgentState>(lua)?;
        if let Some(job) = st.active_job.as_ref() {
            job.cancel();
        }
        st.active_job = None;
        st.messages.clear();
        st.status = "idle".to_string();
    }
    render_panel(lua)
}

pub fn build(lua: &Lua) -> LuaResult<LuaTable> {
    let tbl = lua.create_table()?;
    tbl.set("toggle", lua.create_function(|lua, ()| toggle(lua))?)?;
    tbl.set(
        "ask",
        lua.create_function(|lua, prompt: Option<String>| match prompt {
            Some(p) if !p.trim().is_empty() => ask_with_prompt(lua, &p, None),
            _ => ask_interactive(lua, None),
        })?,
    )?;
    tbl.set("stop", lua.create_function(|lua, ()| stop_inner(lua))?)?;
    tbl.set("clear", lua.create_function(|lua, ()| clear_inner(lua))?)?;
    Ok(tbl)
}
