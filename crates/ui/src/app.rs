//! Lightweight Elm/TEA-style dual-pane TUI runtime for `nvim_core` plugins.
//!
//! Keeps state transitions (`update`) and rendering descriptions (`view_left` / `view_right`)
//! pure and unit-testable with zero `mlua` calls inside `update`, while releasing `AppData`
//! borrows before executing Neovim side effects to prevent re-entrancy panics.

use mlua::prelude::*;
use nvim_sdk::nvim;

use crate::renderer::{PaneView, apply_pane_view};

/// Declarative side-effect instruction returned by [`TuiApp::update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    None,
    Redraw,
    Close,
    OpenFile {
        path: String,
        line: Option<i64>,
        col: Option<i64>,
    },
    NotifyWarn(String),
}

/// Declarative dual-pane Neovim TUI application contract.
pub trait TuiApp: 'static {
    type Msg: 'static;

    fn update(&mut self, msg: Self::Msg) -> Effect;
    fn view_left(&self) -> PaneView;
    fn view_right(&self) -> PaneView;
}

struct AppSlot<A: TuiApp> {
    app: A,
    ui: Option<LuaTable>,
}

/// Attach a `TuiApp` instance and its open `split_float` handle to `lua`'s `AppData`.
pub fn mount<A: TuiApp>(lua: &Lua, app: A, ui: LuaTable) -> LuaResult<()> {
    lua.set_app_data(AppSlot { app, ui: Some(ui) });
    redraw::<A>(lua)
}

/// Clear the stored `split_float` handle when the UI closes.
pub fn unmount<A: TuiApp>(lua: &Lua) {
    if let Ok(Some(mut slot)) = lua.try_app_data_mut::<AppSlot<A>>() {
        slot.ui = None;
    }
}

/// Render both panes of a mounted [`TuiApp`] using [`apply_pane_view`].
pub fn redraw<A: TuiApp>(lua: &Lua) -> LuaResult<()> {
    let (ui, left_view, right_view) = {
        let Ok(Some(slot)) = lua.try_app_data_ref::<AppSlot<A>>() else {
            return Ok(());
        };
        let Some(ui) = slot.ui.clone() else {
            return Ok(());
        };
        (ui, slot.app.view_left(), slot.app.view_right())
    };

    let is_open = ui
        .get::<LuaFunction>("is_open")
        .and_then(|f| f.call::<bool>(()))
        .unwrap_or(false);
    if !is_open {
        return Ok(());
    }

    let left_buf: i64 = ui.get("left_buf")?;
    let right_buf: i64 = ui.get("right_buf")?;
    let left_win: i64 = ui.get("left_win")?;
    let ns: i64 = ui.get("ns")?;

    apply_pane_view(lua, left_buf, Some(left_win), ns, &left_view)?;
    apply_pane_view(lua, right_buf, None, ns, &right_view)
}

/// Dispatch a message to a mounted [`TuiApp`], releasing `AppData` before running any [`Effect`].
pub fn dispatch<A: TuiApp>(lua: &Lua, msg: A::Msg) -> LuaResult<()> {
    let (ui, effect) = {
        let Ok(Some(mut slot)) = lua.try_app_data_mut::<AppSlot<A>>() else {
            return Ok(());
        };
        let ui = slot.ui.clone();
        let effect = slot.app.update(msg);
        (ui, effect)
    };

    match effect {
        Effect::None => Ok(()),
        Effect::Redraw => redraw::<A>(lua),
        Effect::Close => close_ui(ui),
        Effect::OpenFile { path, line, col } => {
            close_ui(ui)?;
            nvim::api(lua)?.open_in_editor(lua, &path, line, col)
        }
        Effect::NotifyWarn(message) => nvim::api(lua)?.notify_warn(&message),
    }
}

fn close_ui(ui: Option<LuaTable>) -> LuaResult<()> {
    let Some(handle) = ui else {
        return Ok(());
    };
    let close_fn: LuaFunction = handle.get("close")?;
    close_fn.call(())
}

#[cfg(test)]
mod tests {
    use nvim_core_types::render::StyledLine;

    use super::*;

    struct CounterApp {
        count: i64,
    }

    enum Msg {
        Inc,
        Reset,
        Quit,
    }

    impl TuiApp for CounterApp {
        type Msg = Msg;

        fn update(&mut self, msg: Self::Msg) -> Effect {
            match msg {
                Msg::Inc => {
                    self.count += 1;
                    Effect::Redraw
                }
                Msg::Reset => {
                    if self.count == 0 {
                        Effect::None
                    } else {
                        self.count = 0;
                        Effect::Redraw
                    }
                }
                Msg::Quit => Effect::Close,
            }
        }

        fn view_left(&self) -> PaneView {
            PaneView::from_lines(vec![StyledLine::styled(
                format!("Count: {}", self.count),
                "Title",
            )])
        }

        fn view_right(&self) -> PaneView {
            PaneView::from_lines(vec![StyledLine::plain("j/k adjust, q close")])
        }
    }

    #[test]
    fn pure_update_and_view_work_without_lua() {
        let mut app = CounterApp { count: 0 };
        assert_eq!(app.update(Msg::Reset), Effect::None);
        assert_eq!(app.update(Msg::Inc), Effect::Redraw);
        assert_eq!(app.count, 1);
        assert_eq!(app.update(Msg::Quit), Effect::Close);

        let left = app.view_left();
        assert_eq!(left.lines.len(), 1);
        assert_eq!(left.lines[0].spans()[0].text, "Count: 1");
    }
}
