//! Multi-instance terminal plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod picker;
pub mod ui;

pub use core::{TermInstance, TermManager, TermMode, resolve_shell, shell_label};

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn dock_items() -> Vec<DockItemSpec> {
        vec![DockItemSpec::action(
            "terminal",
            "",
            "[Term]",
            config::PLUGIN_ID,
            "toggle",
        )]
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::TOGGLE.key, ui::toggle),
            ActionSpec::new(keys::TOGGLE_FLOAT.key, ui::toggle_float),
            ActionSpec::new(keys::TOGGLE_BOTTOM.key, ui::toggle_bottom),
            ActionSpec::new(keys::LIST.key, ui::list_instances),
            ActionSpec::new(keys::NEW.key, |lua| ui::new_instance(lua, None)),
            ActionSpec::new(keys::PREV.key, ui::prev_instance),
            ActionSpec::new(keys::CLOSE.key, ui::close_active),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreTerminal",
                "Toggle nvim_core terminal (default mode)",
                |lua, _| ui::toggle(lua),
            ),
            CommandSpec::with_optional_arg(
                "NvimCoreTerminalNew",
                "Create a new nvim_core terminal instance",
                |lua, opts| {
                    let args: String = opts.get("args").unwrap_or_default();
                    let mode = (!args.is_empty()).then_some(args.as_str());
                    ui::new_instance(lua, mode)
                },
            ),
            CommandSpec::simple(
                "NvimCoreTerminalList",
                "List and manage nvim_core terminal instances",
                |lua, _| ui::list_instances(lua),
            ),
            CommandSpec::simple(
                "NvimCoreTerminalNext",
                "Switch to next nvim_core terminal instance",
                |lua, _| ui::next_instance(lua),
            ),
            CommandSpec::simple(
                "NvimCoreTerminalPrev",
                "Switch to previous nvim_core terminal instance",
                |lua, _| ui::prev_instance(lua),
            ),
            CommandSpec::simple(
                "NvimCoreTerminalClose",
                "Close active nvim_core terminal instance (with confirmation)",
                |lua, _| ui::close_active(lua),
            ),
        ]
    }
}
