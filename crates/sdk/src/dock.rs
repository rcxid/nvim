//! Runtime registry for plugin-declared [`DockItemSpec`] entries.

use mlua::prelude::*;
use nvim_core_types::dock::DockItemSpec;

#[derive(Default)]
struct DockRegistry {
    items: Vec<DockItemSpec>,
}

/// Store all dock items collected from `MODULES` during `nvim_core` initialization.
pub fn register_items(lua: &Lua, items: Vec<DockItemSpec>) -> LuaResult<()> {
    *crate::nvim::state_mut::<DockRegistry>(lua)? = DockRegistry { items };
    Ok(())
}

/// Return a snapshot of all registered dock items.
pub fn items(lua: &Lua) -> LuaResult<Vec<DockItemSpec>> {
    Ok(crate::nvim::state_ref::<DockRegistry>(lua)?.items.clone())
}
