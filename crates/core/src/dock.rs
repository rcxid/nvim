//! Pure data contract for plugin-registered bottom dock items (zero `mlua`).

/// Category of an item registered for display inside the dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockItemKind {
    Action,
    Info,
}

/// Declarative descriptor published by plugins via `Plugin::dock_items()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DockItemSpec {
    pub id: &'static str,
    pub kind: DockItemKind,
    pub icon: &'static str,
    pub text: &'static str,
    pub plugin: &'static str,
    pub action: &'static str,
}

impl DockItemSpec {
    /// Construct a clickable action button backed by `nvim_core.<plugin>.<action>()`.
    pub const fn action(
        id: &'static str,
        icon: &'static str,
        text: &'static str,
        plugin: &'static str,
        action: &'static str,
    ) -> Self {
        Self {
            id,
            kind: DockItemKind::Action,
            icon,
            text,
            plugin,
            action,
        }
    }

    /// Construct a display-only info item rendered by `dock`.
    pub const fn info(id: &'static str, icon: &'static str, text: &'static str) -> Self {
        Self {
            id,
            kind: DockItemKind::Info,
            icon,
            text,
            plugin: "",
            action: "",
        }
    }
}
