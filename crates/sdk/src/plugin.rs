//! Unified plugin contract and zero-overhead static registry entry.

use mlua::prelude::*;
use nvim_core_types::{dock::DockItemSpec, settings::PluginSpec};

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
}

impl ModuleEntry {
    pub const fn of<P: Plugin>() -> Self {
        Self {
            name: P::NAME,
            build: P::build,
            schema: P::schema,
            dock_items: P::dock_items,
        }
    }
}
