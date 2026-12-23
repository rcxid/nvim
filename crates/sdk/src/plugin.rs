//! Unified plugin contract and zero-overhead static registry entry.

use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};

/// Declarative Rust action handler published by a plugin via `Plugin::actions()`.
#[derive(Clone, Copy)]
pub struct ActionSpec {
    pub key: &'static str,
    pub handler: fn(&Lua) -> LuaResult<()>,
}

impl ActionSpec {
    pub const fn new(key: &'static str, handler: fn(&Lua) -> LuaResult<()>) -> Self {
        Self { key, handler }
    }
}

/// Unified contract implemented by every `nvim_core` module/plugin.
pub trait Plugin {
    const NAME: &'static str;

    fn build(lua: &Lua) -> LuaResult<LuaTable>;

    fn schema() -> Option<PluginSpec> {
        None
    }

    fn dock_items() -> Vec<DockItemSpec> {
        Vec::new()
    }

    fn actions() -> Vec<ActionSpec> {
        Vec::new()
    }

    fn settings(lua: &Lua) -> crate::settings::PluginSettings<'_> {
        crate::settings::PluginSettings::new(lua, Self::NAME)
    }
}

/// Zero-overhead static table entry created from any `Plugin` implementation via `const fn of`.
pub struct ModuleEntry {
    pub name: &'static str,
    pub build: fn(&Lua) -> LuaResult<LuaTable>,
    pub schema: fn() -> Option<PluginSpec>,
    pub dock_items: fn() -> Vec<DockItemSpec>,
    pub actions: fn() -> Vec<ActionSpec>,
}

impl ModuleEntry {
    pub const fn of<P: Plugin>() -> Self {
        Self {
            name: P::NAME,
            build: P::build,
            schema: P::schema,
            dock_items: P::dock_items,
            actions: P::actions,
        }
    }
}
