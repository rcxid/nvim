# 原生分屏槽位管理设计（`PanelSlot`）

> 状态：**设计草案**  
> 目标：在不破坏 Neovim 原生 split 生态（`:vsplit` / `:split` / `<C-w>` / `:help` / LSP 浮窗）的前提下，统一收口散落在 `tree`、`terminal`、`tabline`、`dock` 中的**常驻面板定位、主编辑区查找、尺寸守卫与尺寸查询**逻辑。

---

## 1. 为什么采用“双层分工”

| 层级 | 适用界面 | 方案 | 原因 |
|---|---|---|---|
| **浮窗层（Float）** | Finder、Scratch、Settings、Picker、Confirm、Toast、悬浮终端 | `nvim_ui::builder::ViewLayout` | 使用独立坐标 `(row, col, width, height)`，天然适合声明式布局树 |
| **分屏层（Split）** | `tree`（左）、`terminal`（下）、未来的 outline/git（右）、主编辑区（中） | `PanelSlot`（本文档） | 保留 Neovim 原生窗口树与全部快捷键生态，避免用浮窗模拟分屏的高维护成本 |

---

## 2. 四个语义槽位

```text
┌──────────┬───────────────────────┬──────────┐
│ Left     │ Center                │ Right    │
│ (tree)   │ (原生编辑区，自由分屏) │ (预留)   │
│          ├───────────────────────┤          │
│          │ Bottom (terminal)     │          │
└──────────┴───────────────────────┴──────────┘
```

- `Left` / `Right`：全高侧边栏（`topleft/botright vsplit`，`winfixwidth = true`）。
- `Bottom`：仅位于主编辑区下方（`belowright split`，`winfixheight = true`），不破坏左侧/右侧栏全高。
- `Center`：用户自由分屏的主编辑区。

---

## 3. 核心抽象与 API（建议放在 `crates/sdk/src/layout.rs` 或 `crates/ui/src/panel.rs`）

> 注意：遵守 `AGENTS.md` 规范，通用层不得硬编码 `"tree"` 或 `"terminal"`，面板通过注册自己的 `win` / `buf` 参与管理。

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelSlot {
    Left,
    Right,
    Bottom,
}

pub struct PanelEntry {
    pub slot: PanelSlot,
    pub id: &'static str,      // 如 "tree" / "terminal"
    pub win: i64,
    pub buf: i64,
    pub fixed_size: i64,       // Left/Right 为宽度，Bottom 为高度
}
```

### 3.1 统一提供的 4 个能力

1. **登记 / 注销面板**：
   - `register(lua, entry)`：面板打开时登记窗口、buffer 与期望固定尺寸。
   - `unregister(lua, id)`：面板隐藏/关闭时注销。
2. **统一查找主编辑区**：
   - `find_center_win(lua) -> LuaResult<Option<i64>>`：遍历当前 tabpage 窗口，跳过所有浮动窗口与已登记的 `Left` / `Right` / `Bottom` 面板窗口。
   - 替换目前分散在 `tree`、`terminal`、`tabline`、`dock` 中各自的 `is_editor_win` 判断。
3. **统一查询槽位尺寸**：
   - `slot_width(lua, slot) -> i64` / `slot_height(lua, slot) -> i64`。
   - `tabline` 与 `dock` 直接查询 `slot_width(lua, PanelSlot::Left)`，不再各自调用 `loaded_core_module("tree").width()`。
4. **统一尺寸守卫**：
   - 在 `WinNew` / `BufWinEnter` 时按登记的 `fixed_size` 恢复 `Left`/`Right` 宽度或 `Bottom` 高度（把目前 `tree/src/ui.rs` 内的守卫逻辑提升为通用能力）。

---

## 4. 小步迁移计划

1. **M1（基础层）**：新增 `PanelSlot` 注册表（`register` / `unregister` / `is_panel_win` / `find_center_win` / `slot_width`），补充纯 Rust 单元测试。
2. **M2（接入 `tree` 与 `terminal`）**：
   - `tree` 打开/关闭时登记/注销 `PanelSlot::Left`；
   - `terminal`（`bottom` 模式）打开/隐藏时登记/注销 `PanelSlot::Bottom`；
   - 打开文件与创建底部分屏统一复用 `find_center_win`。
3. **M3（清理 `tabline` 与 `dock`）**：
   - 移除 `is_editor_win` 重复逻辑与 `loaded_core_module("tree").width()`；
   - 统一改用 `find_center_win` 与 `slot_width(PanelSlot::Left)`。
4. **M4（扩展预留）**：后续新增右侧 outline / git 面板时，直接登记 `PanelSlot::Right` 即可自动融入布局与编辑区保护。

---

## 5. 约束与边界

- **遵循 `AGENTS.md`**：通用层零业务插件 ID 硬编码、零递归、零 tuple 返回、零 `.unwrap()` / `.expect()`。
- **不接管 `Center` 内部布局**：用户对编辑区的 `:vsplit` / `:split` / 调整比例完全交由 Neovim 原生处理。
- **不替代 `ViewLayout`**：所有浮窗组件继续使用 `nvim_ui::builder::ViewLayout`。
