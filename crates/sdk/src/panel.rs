//! Generic native-split panel slot registry (`Left` / `Right` / `Bottom`).
//!
//! Keeps `Center` (editor windows) free for native Neovim splits while centralizing
//! panel registration, center-window discovery, slot width queries, and size guards
//! without hardcoding any business plugin IDs.

use mlua::prelude::*;

use crate::nvim;

/// Semantic screen edge occupied by a persistent native-split panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelSlot {
    Left,
    Right,
    Bottom,
}

/// Registration entry for a live native-split panel window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelEntry {
    pub slot: PanelSlot,
    pub id: &'static str,
    pub title: &'static str,
    pub win: i64,
    pub buf: i64,
    pub fixed_size: i64,
}

#[derive(Default)]
struct PanelStore {
    entries: Vec<PanelEntry>,
}

impl PanelStore {
    fn register(&mut self, entry: PanelEntry) {
        self.entries
            .retain(|existing| existing.id != entry.id && existing.win != entry.win);
        self.entries.push(entry);
    }

    fn unregister(&mut self, id: &str) {
        self.entries.retain(|existing| existing.id != id);
    }

    fn is_panel_win(&self, win: i64) -> bool {
        self.entries.iter().any(|existing| existing.win == win)
    }

    fn first_in_slot(&self, slot: PanelSlot) -> Option<&PanelEntry> {
        self.entries.iter().find(|existing| existing.slot == slot)
    }
}

/// Register (or update) a live panel window in a [`PanelSlot`].
pub fn register(lua: &Lua, entry: PanelEntry) -> LuaResult<()> {
    nvim::state_mut::<PanelStore>(lua)?.register(entry);
    Ok(())
}

/// Remove a panel registration by its stable `id`.
pub fn unregister(lua: &Lua, id: &str) -> LuaResult<()> {
    nvim::state_mut::<PanelStore>(lua)?.unregister(id);
    Ok(())
}

/// Return a snapshot of all currently registered panels.
pub fn entries(lua: &Lua) -> LuaResult<Vec<PanelEntry>> {
    Ok(nvim::state_ref::<PanelStore>(lua)?.entries.clone())
}

/// Return `true` if `win` is currently registered in any [`PanelSlot`].
pub fn is_panel_win(lua: &Lua, win: i64) -> bool {
    nvim::state_ref::<PanelStore>(lua)
        .map(|st| st.is_panel_win(win))
        .unwrap_or(false)
}

/// Return `true` if `win` is a valid non-floating window outside every registered [`PanelSlot`].
pub fn is_center_win(lua: &Lua, win: i64) -> bool {
    let Ok(api) = nvim::api(lua) else {
        return false;
    };
    if !api.win_is_valid(win).unwrap_or(false) {
        return false;
    }
    if let Ok(cfg) = api.win_get_config(win) {
        if let Ok(rel) = cfg.get::<String>("relative") {
            if !rel.is_empty() {
                return false;
            }
        }
    }
    !is_panel_win(lua, win)
}

/// Find the first valid center (editor) window in the current tabpage.
pub fn find_center_win(lua: &Lua) -> LuaResult<Option<i64>> {
    let wins = nvim::api(lua)?.tabpage_list_wins(0).unwrap_or_default();
    Ok(wins.into_iter().find(|&w| is_center_win(lua, w)))
}

/// Return the live window width of the panel occupying `slot`, or `0` if none is open.
pub fn slot_width(lua: &Lua, slot: PanelSlot) -> LuaResult<i64> {
    let maybe_win = nvim::state_ref::<PanelStore>(lua)?
        .first_in_slot(slot)
        .map(|e| e.win);
    let Some(win) = maybe_win else {
        return Ok(0);
    };
    let api = nvim::api(lua)?;
    if !api.win_is_valid(win).unwrap_or(false) {
        return Ok(0);
    }
    Ok(api.win_get_width(win).unwrap_or(0))
}

/// Return the declared `title` of the panel occupying `slot`, or an empty string if none.
pub fn slot_title(lua: &Lua, slot: PanelSlot) -> LuaResult<String> {
    let maybe_title = nvim::state_ref::<PanelStore>(lua)?
        .first_in_slot(slot)
        .map(|e| e.title.to_string());
    Ok(maybe_title.unwrap_or_default())
}

/// Return the declared `fixed_size` of the panel occupying `slot`, or `0` if none is registered.
pub fn slot_fixed_size(lua: &Lua, slot: PanelSlot) -> LuaResult<i64> {
    Ok(nvim::state_ref::<PanelStore>(lua)?
        .first_in_slot(slot)
        .map_or(0, |e| e.fixed_size))
}

/// Restore declared widths for all valid `Left` and `Right` sidebars.
pub fn restore_side_widths(lua: &Lua) -> LuaResult<()> {
    let snapshot = entries(lua)?;
    let api = nvim::api(lua)?;
    for entry in snapshot {
        if matches!(entry.slot, PanelSlot::Left | PanelSlot::Right)
            && entry.fixed_size > 0
            && api.win_is_valid(entry.win).unwrap_or(false)
        {
            let _ = api.win_set_width(entry.win, entry.fixed_size);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_registers_replaces_and_unregisters_panels() {
        let mut store = PanelStore::default();
        store.register(PanelEntry {
            slot: PanelSlot::Left,
            id: "alpha",
            title: " Alpha",
            win: 10,
            buf: 1,
            fixed_size: 30,
        });
        assert!(store.is_panel_win(10));
        assert_eq!(
            store.first_in_slot(PanelSlot::Left).map(|e| e.id),
            Some("alpha")
        );
        assert_eq!(
            store.first_in_slot(PanelSlot::Left).map(|e| e.title),
            Some(" Alpha")
        );
        assert_eq!(store.first_in_slot(PanelSlot::Right), None);

        // Replacing same id updates win and fixed_size without duplicating.
        store.register(PanelEntry {
            slot: PanelSlot::Left,
            id: "alpha",
            title: " Alpha",
            win: 11,
            buf: 1,
            fixed_size: 32,
        });
        assert!(!store.is_panel_win(10));
        assert!(store.is_panel_win(11));
        assert_eq!(store.entries.len(), 1);
        assert_eq!(
            store.first_in_slot(PanelSlot::Left).map(|e| e.fixed_size),
            Some(32)
        );

        store.register(PanelEntry {
            slot: PanelSlot::Bottom,
            id: "beta",
            title: " Beta",
            win: 20,
            buf: 2,
            fixed_size: 14,
        });
        assert_eq!(store.entries.len(), 2);
        assert_eq!(
            store.first_in_slot(PanelSlot::Bottom).map(|e| e.id),
            Some("beta")
        );

        store.unregister("alpha");
        assert!(!store.is_panel_win(11));
        assert!(store.is_panel_win(20));
    }
}
