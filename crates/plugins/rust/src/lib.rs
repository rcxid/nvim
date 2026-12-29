//! Lightweight `rust-analyzer` extension actions plugin for `nvim_core`.

pub mod config;
pub mod core;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct RustPlugin;

impl Plugin for RustPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::EXPAND_MACRO.key, ui::expand_macro),
            ActionSpec::new(keys::OPEN_CARGO.key, ui::open_cargo),
            ActionSpec::new(keys::PARENT_MODULE.key, ui::parent_module),
            ActionSpec::new(keys::RELOAD_WORKSPACE.key, ui::reload_workspace),
            ActionSpec::new(keys::RUNNABLES.key, ui::runnables),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreRustExpandMacro",
                "Recursively expand the Rust macro under the cursor",
                |lua, _| ui::expand_macro(lua),
            ),
            CommandSpec::simple(
                "NvimCoreRustOpenCargo",
                "Open Cargo.toml for the current Rust file",
                |lua, _| ui::open_cargo(lua),
            ),
            CommandSpec::simple(
                "NvimCoreRustParentModule",
                "Jump to the parent module of the current Rust file",
                |lua, _| ui::parent_module(lua),
            ),
            CommandSpec::simple(
                "NvimCoreRustReloadWorkspace",
                "Reload rust-analyzer Cargo workspace",
                |lua, _| ui::reload_workspace(lua),
            ),
            CommandSpec::simple(
                "NvimCoreRustRunnables",
                "Pick and run a rust-analyzer runnable target",
                |lua, _| ui::runnables(lua),
            ),
        ]
    }

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }
}
