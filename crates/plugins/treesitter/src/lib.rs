//! Built-in `vim.treesitter` management plugin for `nvim_core`.

pub mod config;
pub mod context;
pub mod installer;
pub mod registry;
pub mod ui;

pub use config::{PLUGIN_ID, keys, plugin_spec};
use mlua::prelude::*;
use nvim_core_types::settings::PluginSpec;
use nvim_sdk::plugin::{ActionSpec, CommandSpec, Plugin};

pub struct TreesitterPlugin;

impl Plugin for TreesitterPlugin {
    const NAME: &'static str = config::PLUGIN_ID;

    fn build(lua: &Lua) -> LuaResult<LuaTable> {
        ui::build(lua)
    }

    fn schema() -> Option<PluginSpec> {
        Some(config::plugin_spec())
    }

    fn actions() -> Vec<ActionSpec> {
        vec![
            ActionSpec::new(keys::TOGGLE.key, ui::toggle_current),
            ActionSpec::new(keys::STATUS.key, ui::status),
            ActionSpec::new(keys::INSTALL.key, ui::install_interactive),
        ]
    }

    fn commands() -> Vec<CommandSpec> {
        vec![
            CommandSpec::simple(
                "NvimCoreTreesitterToggle",
                "Toggle vim.treesitter highlighting for the current buffer",
                |lua, _| ui::toggle_current(lua),
            ),
            CommandSpec::simple(
                "NvimCoreTreesitterStatus",
                "Show Tree-sitter parser status for the current buffer and curated list",
                |lua, _| ui::status(lua),
            ),
            CommandSpec::with_optional_arg(
                "NvimCoreTreesitterInstall",
                "Install a curated Tree-sitter parser and its highlight queries",
                |lua, opts| {
                    let arg: Option<String> = opts.get("args")?;
                    let trimmed = arg.unwrap_or_default();
                    let lang = trimmed.trim();
                    if lang.is_empty() {
                        ui::install_interactive(lua)
                    } else {
                        ui::install_lang(lua, lang)
                    }
                },
            ),
        ]
    }
}
