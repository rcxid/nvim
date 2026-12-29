//! Workspace-aware `Cargo.toml` version hints and navigation plugin for `nvim_core`.

pub mod completion;
pub mod config;
pub mod edit;
pub mod index;
pub mod ui;
pub mod workspace;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct CratesPlugin;

impl Plugin for CratesPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::REFRESH.key, ui::refresh_current),
            ActionSpec::new(keys::UPGRADE.key, ui::upgrade_current),
            ActionSpec::new(keys::UPGRADE_ALL.key, ui::upgrade_all),
            ActionSpec::new(keys::SORT.key, ui::sort_current),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreCratesRefresh",
                "Refresh Cargo index hints for open Cargo.toml buffers",
                |lua, _| ui::refresh_current(lua),
            ),
            CommandSpec::simple(
                "NvimCoreCratesUpgrade",
                "Upgrade the dependency under the cursor (rewrites workspace root if inherited)",
                |lua, _| ui::upgrade_current(lua),
            ),
            CommandSpec::simple(
                "NvimCoreCratesUpgradeAll",
                "Upgrade all compatible upgradable dependencies in the current Cargo.toml",
                |lua, _| ui::upgrade_all(lua),
            ),
            CommandSpec::simple(
                "NvimCoreCratesSort",
                "Alphabetically sort dependency sections in the current Cargo.toml",
                |lua, _| ui::sort_current(lua),
            ),
        ]
    }
}
