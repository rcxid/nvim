//! Multi-instance terminal picker mounted with `nvim_ui`'s declarative [`ViewLayout`].

use mlua::prelude::*;
use nvim_core_types::render::StyledLine;
use nvim_sdk::nvim;
use nvim_ui::{
    builder::{MountedView, View, ViewLayout},
    components::{MenuOpts, Toast, viewport_rect},
    layout::{Size, WinRect},
};

use crate::{core::shell_label, ui};

const PANE_LIST: &str = "terminals";

#[derive(Default)]
struct PickerState {
    view: Option<MountedView>,
    ids: Vec<u64>,
    closing: bool,
}

fn compute_area(lua: &Lua) -> LuaResult<WinRect> {
    let vp = viewport_rect(lua)?;
    let width = 56.min((vp.width - 4).max(30));
    let height = 10.min((vp.height - 4).max(4));
    Ok(WinRect {
        row: ((vp.height - height) / 2).max(0),
        col: ((vp.width - width) / 2).max(0),
        width,
        height,
    })
}

/// Close the terminal picker if it is currently open.
pub fn close(lua: &Lua) -> LuaResult<()> {
    let view = {
        let mut st = nvim::state_mut::<PickerState>(lua)?;
        if st.closing {
            return Ok(());
        }
        st.closing = true;
        st.ids.clear();
        st.view.take()
    };
    if let Some(v) = view {
        v.close(lua)?;
    }
    nvim::state_mut::<PickerState>(lua)?.closing = false;
    Ok(())
}

/// Open the floating terminal instance picker.
pub fn open(lua: &Lua) -> LuaResult<()> {
    ui::setup_inner(lua)?;
    let _ = close(lua);

    let snapshot = ui::instances_snapshot(lua)?;
    if snapshot.instances.is_empty() {
        return Toast::info(lua, "No active terminal instances");
    }

    let layout = ViewLayout::horizontal(0).child(
        Size::Fill,
        View::menu(
            PANE_LIST,
            MenuOpts::default().with_title("Terminals").focus(true),
        ),
    );

    let on_close = lua.create_function(|lua, ()| close(lua))?;
    let view = layout.mount(lua, "NvimCoreTerminalPicker", compute_area, on_close)?;
    let Some(menu) = view.menu(PANE_LIST) else {
        let _ = view.close(lua);
        return Ok(());
    };

    let mut styled_lines = Vec::with_capacity(snapshot.instances.len());
    let mut ids = Vec::with_capacity(snapshot.instances.len());
    let mut initial_row = 1;
    for (idx, inst) in snapshot.instances.iter().enumerate() {
        let is_active = Some(inst.id) == snapshot.active_id;
        if is_active {
            initial_row = idx + 1;
        }
        let marker = if is_active { "▸ " } else { "  " };
        let line = StyledLine::plain(marker)
            .push_styled(
                inst.name.clone(),
                if is_active { "Title" } else { "Normal" },
            )
            .push_styled(
                format!("  ({})  {}", shell_label(&inst.shell), inst.cwd),
                "Comment",
            );
        styled_lines.push(line);
        ids.push(inst.id);
    }

    menu.set_items(lua, styled_lines, Some(initial_row))?;

    let menu_select = menu.clone();
    menu.bind_keymap(
        lua,
        "n",
        "<CR>",
        lua.create_function(move |lua, ()| {
            let row = menu_select.selected_row(lua)?;
            let id = nvim::state_ref::<PickerState>(lua)?
                .ids
                .get(row.saturating_sub(1))
                .copied();
            close(lua)?;
            if let Some(id) = id {
                ui::activate_instance(lua, id)?;
            }
            Ok(())
        })?,
    )?;
    menu.bind_keymap(
        lua,
        "n",
        "n",
        lua.create_function(|lua, ()| {
            close(lua)?;
            let mode = ui::default_mode(lua);
            let _ = ui::spawn_instance(lua, mode)?;
            Ok(())
        })?,
    )?;
    let menu_del = menu.clone();
    menu.bind_keymap(
        lua,
        "n",
        "d",
        lua.create_function(move |lua, ()| {
            let row = menu_del.selected_row(lua)?;
            let id = nvim::state_ref::<PickerState>(lua)?
                .ids
                .get(row.saturating_sub(1))
                .copied();
            close(lua)?;
            if let Some(id) = id {
                ui::confirm_close_instance(lua, id)?;
            }
            Ok(())
        })?,
    )?;
    for lhs in ["q", "<Esc>"] {
        menu.bind_keymap(lua, "n", lhs, lua.create_function(|lua, ()| close(lua))?)?;
    }

    let mut st = nvim::state_mut::<PickerState>(lua)?;
    st.view = Some(view);
    st.ids = ids;
    Ok(())
}
