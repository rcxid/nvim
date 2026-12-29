//! Dual-backend Code Agent plugin for `nvim_core`.

pub mod backend;
pub mod config;
pub mod context;
pub mod protocol;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin, VisibilitySpec};

pub struct AgentPlugin;

impl Plugin for AgentPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn visibility() -> Vec<VisibilitySpec> {
        vec![
            VisibilitySpec::when_str(keys::CLI_PRESET.key, keys::BACKEND.key, "cli"),
            VisibilitySpec::when_str(keys::CLI_CMD.key, keys::CLI_PRESET.key, "custom"),
            VisibilitySpec::when_str(keys::BASE_URL.key, keys::BACKEND.key, "http"),
            VisibilitySpec::when_str(keys::MODEL.key, keys::BACKEND.key, "http"),
            VisibilitySpec::when_str(keys::API_KEY_ENV.key, keys::BACKEND.key, "http"),
            VisibilitySpec::when_str(keys::MAX_STEPS.key, keys::BACKEND.key, "http"),
            VisibilitySpec::when_str(keys::AUTO_APPROVE_READ.key, keys::BACKEND.key, "http"),
        ]
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::TOGGLE.key, ui::toggle),
            ActionSpec::new(keys::ASK.key, |lua| ui::ask_interactive(lua, None)),
            ActionSpec::new(keys::PRESET.key, ui::select_preset),
            ActionSpec::new(keys::CLEAR.key, ui::clear_inner),
            ActionSpec::new(keys::STOP.key, ui::stop_inner),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreAgentToggle",
                "Toggle the right-side Code Agent panel",
                |lua, _| ui::toggle(lua),
            ),
            CommandSpec::with_optional_arg(
                "NvimCoreAgentAsk",
                "Ask the Code Agent (uses current selection when invoked with a range)",
                |lua, opts| {
                    let arg: Option<String> = opts.get("args")?;
                    let range_count: i64 = opts.get::<Option<i64>>("range")?.unwrap_or(0);
                    let line_range = if range_count > 0 {
                        let l1: i64 = opts.get("line1")?;
                        let l2: i64 = opts.get("line2")?;
                        Some((l1, l2))
                    } else {
                        None
                    };
                    let trimmed = arg.unwrap_or_default();
                    if trimmed.trim().is_empty() {
                        ui::ask_interactive(lua, line_range)
                    } else {
                        ui::ask_with_prompt(lua, &trimmed, line_range)
                    }
                },
            ),
            CommandSpec::simple(
                "NvimCoreAgentStop",
                "Stop the currently running Agent task",
                |lua, _| ui::stop_inner(lua),
            ),
            CommandSpec::simple(
                "NvimCoreAgentClear",
                "Clear the current Agent conversation history",
                |lua, _| ui::clear_inner(lua),
            ),
            CommandSpec::simple(
                "NvimCoreAgentPreset",
                "Switch Agent CLI preset (codex, gemini, custom)",
                |lua, _| ui::select_preset(lua),
            ),
        ]
    }
}
