//! Unified plugin contract and zero-overhead static registry entry.

use mlua::prelude::*;
use nvim_core_types::{
    dock::DockItemSpec,
    settings::{PluginSpec, SettingValue},
};

/// Declarative conditional visibility rule published by a plugin via `Plugin::visibility()`.
#[derive(Debug, Clone)]
pub struct VisibilitySpec {
    pub key: &'static str,
    pub depends_on_key: &'static str,
    pub equals: SettingValue,
}

impl VisibilitySpec {
    pub fn when_str(key: &'static str, depends_on_key: &'static str, equals: &str) -> Self {
        Self {
            key,
            depends_on_key,
            equals: SettingValue::String(equals.to_string()),
        }
    }
}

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

/// Declarative user command published by a plugin via `Plugin::commands()`.
#[derive(Clone, Copy)]
pub struct CommandSpec {
    pub name: &'static str,
    pub desc: &'static str,
    pub range: bool,
    pub optional_arg: bool,
    pub handler: fn(&Lua, &LuaTable) -> LuaResult<()>,
}

impl CommandSpec {
    pub const fn simple(
        name: &'static str,
        desc: &'static str,
        handler: fn(&Lua, &LuaTable) -> LuaResult<()>,
    ) -> Self {
        Self {
            name,
            desc,
            range: false,
            optional_arg: false,
            handler,
        }
    }

    pub const fn with_range(
        name: &'static str,
        desc: &'static str,
        handler: fn(&Lua, &LuaTable) -> LuaResult<()>,
    ) -> Self {
        Self {
            name,
            desc,
            range: true,
            optional_arg: false,
            handler,
        }
    }

    pub const fn with_optional_arg(
        name: &'static str,
        desc: &'static str,
        handler: fn(&Lua, &LuaTable) -> LuaResult<()>,
    ) -> Self {
        Self {
            name,
            desc,
            range: false,
            optional_arg: true,
            handler,
        }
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

    fn commands() -> Vec<CommandSpec> {
        Vec::new()
    }

    fn visibility() -> Vec<VisibilitySpec> {
        Vec::new()
    }

    /// Hook invoked after all modules have registered schemas, dock items, actions, and commands.
    fn post_register(_lua: &Lua) -> LuaResult<()> {
        Ok(())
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
    pub commands: fn() -> Vec<CommandSpec>,
    pub visibility: fn() -> Vec<VisibilitySpec>,
    pub post_register: fn(&Lua) -> LuaResult<()>,
}

impl ModuleEntry {
    pub const fn of<P: Plugin>() -> Self {
        Self {
            name: P::NAME,
            build: P::build,
            schema: P::schema,
            dock_items: P::dock_items,
            actions: P::actions,
            commands: P::commands,
            visibility: P::visibility,
            post_register: P::post_register,
        }
    }
}
