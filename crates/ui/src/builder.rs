//! Declarative fluent builder for mounting nested `Layout` trees with live Neovim components.
//!
//! Uses explicit `Vec` stacks (no recursion) and automatically wires `VimResized` reflow and
//! `WinClosed` linked cleanup across every mounted window.

use std::collections::HashMap;

use mlua::prelude::*;
use nvim_sdk::nvim;

use crate::{
    components::{Input, InputOpts, Menu, MenuOpts, Popup, PopupOpts, Preview, PreviewOpts},
    layout::{Direction, Layout, Size, WinRect},
};

/// Declarative child node inside a [`ViewLayout`].
#[derive(Debug, Clone)]
pub enum ViewNode {
    Popup { id: &'static str, opts: PopupOpts },
    Input { id: &'static str, opts: InputOpts },
    Menu { id: &'static str, opts: MenuOpts },
    Preview { id: &'static str, opts: PreviewOpts },
    Split(ViewLayout),
}

impl From<ViewLayout> for ViewNode {
    fn from(layout: ViewLayout) -> Self {
        Self::Split(layout)
    }
}

/// A sized child entry inside a [`ViewLayout`].
#[derive(Debug, Clone)]
pub struct ViewChild {
    pub size: Size,
    pub node: ViewNode,
}

/// Fluent declarative tree combining [`Layout`] geometry and `nvim_ui` components.
#[derive(Debug, Clone)]
pub struct ViewLayout {
    pub dir: Direction,
    pub gap: i64,
    pub children: Vec<ViewChild>,
}

/// Lightweight node constructors for fluent [`ViewLayout::child`] chaining.
pub struct View;

impl View {
    pub fn popup(id: &'static str, opts: PopupOpts) -> ViewNode {
        ViewNode::Popup { id, opts }
    }

    pub fn input(id: &'static str, opts: InputOpts) -> ViewNode {
        ViewNode::Input { id, opts }
    }

    pub fn menu(id: &'static str, opts: MenuOpts) -> ViewNode {
        ViewNode::Menu { id, opts }
    }

    pub fn preview(id: &'static str, opts: PreviewOpts) -> ViewNode {
        ViewNode::Preview { id, opts }
    }
}

/// Collection of live windows created by [`ViewLayout::mount`].
#[derive(Clone)]
pub struct MountedView {
    pub augroup: i64,
    popups: HashMap<&'static str, Popup>,
    inputs: HashMap<&'static str, Input>,
    menus: HashMap<&'static str, Menu>,
    previews: HashMap<&'static str, Preview>,
}

impl MountedView {
    pub fn popup(&self, id: &str) -> Option<Popup> {
        self.popups.get(id).cloned()
    }

    pub fn input(&self, id: &str) -> Option<Input> {
        self.inputs.get(id).cloned()
    }

    pub fn menu(&self, id: &str) -> Option<Menu> {
        self.menus.get(id).cloned()
    }

    pub fn preview(&self, id: &str) -> Option<Preview> {
        self.previews.get(id).cloned()
    }

    /// Return `true` if any mounted window is still valid.
    pub fn is_open(&self, lua: &Lua) -> bool {
        let Ok(api) = nvim::api(lua) else {
            return false;
        };
        self.popups
            .values()
            .any(|p| api.win_is_valid(p.win).unwrap_or(false))
    }

    /// Delete the shared augroup and close every mounted window.
    pub fn close(&self, lua: &Lua) -> LuaResult<()> {
        if let Ok(api) = nvim::api(lua) {
            let _ = api.del_augroup_by_id(self.augroup);
        }
        for popup in self.popups.values() {
            popup.close(lua)?;
        }
        Ok(())
    }
}

struct SplitEntry<'a> {
    layout: &'a ViewLayout,
}

impl ViewLayout {
    pub fn horizontal(gap: i64) -> Self {
        Self {
            dir: Direction::Horizontal,
            gap: gap.max(0),
            children: Vec::new(),
        }
    }

    pub fn vertical(gap: i64) -> Self {
        Self {
            dir: Direction::Vertical,
            gap: gap.max(0),
            children: Vec::new(),
        }
    }

    pub fn child(mut self, size: Size, node: impl Into<ViewNode>) -> Self {
        self.children.push(ViewChild {
            size,
            node: node.into(),
        });
        self
    }

    /// Convert this `ViewLayout` into a pure geometry [`Layout`] iteratively (no recursion).
    pub fn to_layout(&self) -> Layout {
        // Build bottom-up using explicit post-order frames to avoid recursion.
        enum Frame<'a> {
            Enter(&'a ViewLayout),
            Exit {
                dir: Direction,
                gap: i64,
                child_sizes: Vec<(Size, Option<&'static str>)>,
            },
        }

        let mut stack = vec![Frame::Enter(self)];
        let mut built: Vec<Layout> = Vec::new();

        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Enter(view) => {
                    let mut child_sizes = Vec::with_capacity(view.children.len());
                    let mut nested = Vec::new();
                    for child in &view.children {
                        match &child.node {
                            ViewNode::Popup { id, .. }
                            | ViewNode::Input { id, .. }
                            | ViewNode::Menu { id, .. }
                            | ViewNode::Preview { id, .. } => {
                                child_sizes.push((child.size, Some(*id)));
                            }
                            ViewNode::Split(sub) => {
                                child_sizes.push((child.size, None));
                                nested.push(sub);
                            }
                        }
                    }
                    stack.push(Frame::Exit {
                        dir: view.dir,
                        gap: view.gap,
                        child_sizes,
                    });
                    // Push nested splits in reverse so pops preserve left-to-right order.
                    for sub in nested.into_iter().rev() {
                        stack.push(Frame::Enter(sub));
                    }
                }
                Frame::Exit {
                    dir,
                    gap,
                    child_sizes,
                } => {
                    let mut layout = match dir {
                        Direction::Horizontal => Layout::horizontal(gap),
                        Direction::Vertical => Layout::vertical(gap),
                    };
                    let nested_count = child_sizes.iter().filter(|(_, id)| id.is_none()).count();
                    let start = built.len().saturating_sub(nested_count);
                    let nested: Vec<Layout> = built.drain(start..).collect();
                    let mut nested_iter = nested.into_iter();
                    for (size, maybe_id) in child_sizes {
                        if let Some(id) = maybe_id {
                            layout = layout.pane(id, size);
                        } else if let Some(sub_layout) = nested_iter.next() {
                            layout = layout.split(size, sub_layout);
                        }
                    }
                    built.push(layout);
                }
            }
        }

        built.pop().unwrap_or_else(|| Layout::horizontal(0))
    }

    /// Compute layout rects, open all windows, and wire `VimResized` + `WinClosed` autocmds.
    pub fn mount(
        self,
        lua: &Lua,
        augroup_name: &str,
        area_fn: impl Fn(&Lua) -> LuaResult<WinRect> + 'static,
        on_close: LuaFunction,
    ) -> LuaResult<MountedView> {
        let layout = self.to_layout();
        let initial_area = area_fn(lua)?;
        let rects = layout.compute(initial_area);

        // Flatten leaf nodes iteratively in declaration order.
        let mut leaves: Vec<ViewNode> = Vec::new();
        let mut stack = vec![SplitEntry { layout: &self }];
        while let Some(entry) = stack.pop() {
            for child in entry.layout.children.iter().rev() {
                match &child.node {
                    ViewNode::Split(sub) => stack.push(SplitEntry { layout: sub }),
                    leaf => leaves.push(leaf.clone()),
                }
            }
        }

        let mut popups = HashMap::new();
        let mut inputs = HashMap::new();
        let mut menus = HashMap::new();
        let mut previews = HashMap::new();
        let mut win_ids = Vec::with_capacity(leaves.len());
        let mut focus_input: Option<(Input, bool)> = None;

        for leaf in leaves {
            match leaf {
                ViewNode::Popup { id, opts } => {
                    let rect = rects.get(id).copied().unwrap_or(initial_area);
                    let popup = Popup::open(lua, rect, opts)?;
                    win_ids.push(popup.win);
                    popups.insert(id, popup);
                }
                ViewNode::Menu { id, opts } => {
                    let rect = rects.get(id).copied().unwrap_or(initial_area);
                    let menu = Menu::open(lua, rect, opts)?;
                    win_ids.push(menu.popup().win);
                    popups.insert(id, menu.popup().clone());
                    menus.insert(id, menu);
                }
                ViewNode::Preview { id, opts } => {
                    let rect = rects.get(id).copied().unwrap_or(initial_area);
                    let preview = Preview::open(lua, rect, opts)?;
                    win_ids.push(preview.popup().win);
                    popups.insert(id, preview.popup().clone());
                    previews.insert(id, preview);
                }
                ViewNode::Input { id, opts } => {
                    let rect = rects.get(id).copied().unwrap_or(initial_area);
                    let start_insert = opts.start_insert;
                    let input = Input::open(lua, rect, opts.start_insert(false))?;
                    win_ids.push(input.popup().win);
                    popups.insert(id, input.popup().clone());
                    focus_input = Some((input.clone(), start_insert));
                    inputs.insert(id, input);
                }
                ViewNode::Split(_) => {}
            }
        }

        if let Some((input, start_insert)) = focus_input {
            input.focus(lua)?;
            if start_insert {
                let _ = nvim::api(lua)?.cmd("startinsert!");
            }
        }

        let augroup = nvim::api(lua)?.create_augroup(lua, augroup_name, true)?;

        let resize_popups = popups.clone();
        let resize_layout = layout;
        let resize_opts = lua.create_table_with_capacity(0, 2)?;
        resize_opts.set("group", augroup)?;
        resize_opts.set(
            "callback",
            lua.create_function(move |lua, ()| {
                let next_area = area_fn(lua)?;
                let next_rects = resize_layout.compute(next_area);
                for (id, popup) in &resize_popups {
                    if let Some(rect) = next_rects.get(id) {
                        popup.set_rect(lua, *rect)?;
                    }
                }
                Ok(())
            })?,
        )?;
        nvim::api(lua)?.create_autocmd("VimResized", &resize_opts)?;

        let close_opts = lua.create_table_with_capacity(0, 2)?;
        close_opts.set("group", augroup)?;
        close_opts.set(
            "callback",
            lua.create_function(move |_, ev: LuaTable| {
                let matched: Option<String> = ev.get("match")?;
                if let Some(win_id) = matched.and_then(|s| s.parse::<i64>().ok()) {
                    if win_ids.contains(&win_id) {
                        on_close.call::<()>(())?;
                    }
                }
                Ok(())
            })?,
        )?;
        nvim::api(lua)?.create_autocmd("WinClosed", &close_opts)?;

        Ok(MountedView {
            augroup,
            popups,
            inputs,
            menus,
            previews,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_nested_view_layout_to_geometry_layout() {
        let view = ViewLayout::vertical(2)
            .child(Size::Fixed(1), View::input("input", InputOpts::default()))
            .child(
                Size::Fill,
                ViewLayout::horizontal(2)
                    .child(Size::Percent(0.4), View::menu("list", MenuOpts::default()))
                    .child(Size::Fill, View::preview("preview", PreviewOpts::default())),
            );
        let rects = view.to_layout().compute(WinRect {
            row: 0,
            col: 0,
            width: 102,
            height: 23,
        });
        assert_eq!(rects.get("input").map(|r| r.height), Some(1));
        assert_eq!(rects.get("list").map(|r| r.width), Some(40));
        assert_eq!(rects.get("preview").map(|r| r.width), Some(60));
        assert_eq!(rects.get("list").map(|r| r.row), Some(3));
    }
}
