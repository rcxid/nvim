# `crates/ui` 轻量级 TUI 框架设计方案（TEA + `StyledLine`）

> 状态：**设计草案（暂未开发）**  
> 目标：在不引入第三方插件、不自造复杂布局引擎的前提下，用最小抽象消除 `tree` / `finder` / `scratch` / `settings_ui` 中重复的高亮偏移计算、Buffer 渲染、光标保持与窗口生命周期代码。

---

## 1. 背景与当前痛点

当前 4 个带 UI 的插件各自重复实现了以下逻辑：

1. **手算高亮字节偏移**：到处写 `prefix.len() as i64`、`row_text.len() as i64`、`(line.len() - meta.len()) as i64`，且需要大量 `// safe:` 标注。
2. **手写 Buffer 刷新流程**：重复 `modifiable = true` → `buf_set_lines` → `buf_clear_namespace` → `buf_set_extmark` → `modifiable = false`。
3. **重复维护窗口状态与事件**：`ui_is_open`、`closing` 防重入、`WinClosed` / `VimResized` 清理、光标 `clamp` 与 `try_from`。
4. **UI 逻辑难以单元测试**：状态变更和 Neovim API 调用混在同一个函数里，只能靠无头 Neovim 验证。

---

## 2. 设计原则

- **利用 Neovim 原生窗口布局**：不造 `Flex` / `Box` / Widget 布局树，继续复用 Neovim 的 split / floating window。
- **渐进抽取，零大爆炸重写**：先抽最痛的 `StyledLine` / `Span`，再收口 `PaneView` 与 `TuiApp`，每个阶段都可独立编译、测试、回滚。
- **纯 Rust 视图与状态机**：`StyledLine`、`Span`、`HighlightSpan`、`update()`、`view()` **零 `mlua` 依赖**，可直接在 `cargo test` 中毫秒级测试。
- **严格遵循 `AGENTS.md` 规范**：
  - 禁止递归；
  - 禁止非单元 tuple 作为函数返回类型（统一使用具名结构体）；
  - 禁止可能不安全的 `as` 转换（安全转换标注 `// safe: <原因>`）；
  - 禁止 `.unwrap()` / `.expect()`，错误统一用 `anyhow` + `nvim::to_lua_err`。

---

## 3. 分层架构

```text
crates/
├── core/                      # 零 mlua 依赖
│   └── src/
│       ├── settings.rs        # 已有：PluginSpec / SettingKey<T>
│       └── render.rs          # 新增：Span / StyledLine / HighlightSpan / RenderedLines
├── ui/                        # 依赖 mlua + sdk + core
│   └── src/
│       ├── lib.rs             # 导出 app / builder / components / layout / renderer
│       ├── layout.rs          # 已有：纯 Rust 布局引擎（Horizontal / Vertical）
│       ├── renderer.rs        # 新增：将 RenderedLines / PaneView 刷到 Neovim buffer
│       └── app.rs             # 新增（阶段 3）：轻量 TuiApp trait 与事件分发壳
└── plugins/
    └── <name>/src/
        ├── lib.rs             # XxxPlugin + impl Plugin
        ├── config.rs          # PLUGIN_ID + keys + plugin_spec()
        ├── core.rs            # 纯业务算法
        └── ui.rs              # State / Msg / update / view（逐渐变薄）
```

> 说明：`crates/core` 已经规划过 `RenderLine`，把 `Span` / `StyledLine` 放进 `crates/core/src/render.rs` 可以保证纯数据契约零 `mlua` 依赖，所有插件的 `core.rs` 也能直接构造带高亮的视图数据。

---

## 4. 阶段 1：`Span` / `StyledLine`（最优先、收益最高）

### 4.1 核心数据结构（`crates/core/src/render.rs`）

```rust
/// 单行内的字节级高亮区间（0-based `[col_start, col_end)`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub row: usize,
    pub col_start: usize,
    pub col_end: usize,
    pub group: String,
}

/// 一行内的一段文本及其可选高亮组。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub hl: Option<&'static str>,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Self { text: text.into(), hl: None }
    }

    pub fn styled(text: impl Into<String>, group: &'static str) -> Self {
        Self { text: text.into(), hl: Some(group) }
    }
}

/// 声明式的一行文本，由多个 `Span` 顺序拼接而成。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyledLine {
    spans: Vec<Span>,
}

impl StyledLine {
    pub fn empty() -> Self {
        Self { spans: Vec::new() }
    }

    pub fn plain(text: impl Into<String>) -> Self {
        Self { spans: vec![Span::plain(text)] }
    }

    pub fn styled(text: impl Into<String>, group: &'static str) -> Self {
        Self { spans: vec![Span::styled(text, group)] }
    }

    pub fn push(mut self, span: Span) -> Self {
        self.spans.push(span);
        self
    }

    pub fn push_plain(self, text: impl Into<String>) -> Self {
        self.push(Span::plain(text))
    }

    pub fn push_styled(self, text: impl Into<String>, group: &'static str) -> Self {
        self.push(Span::styled(text, group))
    }
}

/// 编译后的渲染结果，可直接交给 Neovim buffer 写入。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderedLines {
    pub lines: Vec<String>,
    pub highlights: Vec<HighlightSpan>,
}
```

### 4.2 自动计算字节偏移

```rust
pub fn render_lines(styled: &[StyledLine]) -> RenderedLines {
    let mut lines = Vec::with_capacity(styled.len());
    let mut highlights = Vec::new();

    for (row, line) in styled.iter().enumerate() {
        let mut buf = String::new();
        for span in &line.spans {
            let col_start = buf.len();
            buf.push_str(&span.text);
            let col_end = buf.len();
            if let Some(group) = span.hl {
                if col_end > col_start {
                    highlights.push(HighlightSpan {
                        row,
                        col_start,
                        col_end,
                        group: group.to_string(),
                    });
                }
            }
        }
        lines.push(buf);
    }

    RenderedLines { lines, highlights }
}
```

### 4.3 改造前后对比（以 `scratch` 列表行为例）

改造前：
```rust
let line = format!(" {:<24}  {}", file.name, meta);
// safe: `line` contains `meta` and list line count/byte lengths fit well within i64.
let meta_start = (line.len() - meta.len()) as i64;
hls.set(
    idx + 1,
    make_hl(lua, idx as i64, meta_start, line.len() as i64, "Comment")?,
)?;
```

改造后：
```rust
let line = StyledLine::plain(format!(" {:<24}  ", file.name))
    .push_styled(meta, "Comment");
```

优点：
- 自动处理 UTF-8 多字节字符（`buf.len()` 始终是精确字节偏移）；
- 空高亮段自动跳过，不会触发 Neovim `Invalid 'end_col': out of range`；
- 业务代码完全不碰 `col_start` / `col_end` / `as i64`。

---

## 5. 阶段 2：`PaneView` 与 `renderer.rs`

在 `crates/ui/src/renderer.rs` 中统一封装 Neovim buffer 写入逻辑，避免每个插件各写一套 `set_pane_lines` + `make_hl`。

```rust
/// 单个窗口（左栏 / 右栏 / 侧边栏）的声明式视图描述。
#[derive(Debug, Clone, Default)]
pub struct PaneView {
    pub lines: Vec<StyledLine>,
    pub filetype: Option<String>,
    /// 1-based 目标光标行；`None` 表示不主动移动光标。
    pub cursor_row: Option<usize>,
}

/// 将 `PaneView` 原子地写入指定 buffer（可选同时更新 win 光标）。
pub fn apply_pane_view(
    lua: &Lua,
    buf: i64,
    win: Option<i64>,
    ns: i64,
    view: &PaneView,
) -> LuaResult<()>
```

内部职责：
1. 调用 `render_lines(&view.lines)` 得到 `RenderedLines`；
2. 统一处理 `modifiable = true` → `buf_set_lines` → `buf_clear_namespace` → `buf_set_extmark`（集中收口仅有的几处 `// safe: buffer line/byte offset` 转换）→ `modifiable = false`；
3. 按需设置 `filetype`；
4. 若指定 `win` 和 `cursor_row`，自动 `clamp` 到 `1..=line_count` 后设置光标。

---

## 6. 阶段 3：轻量 `TuiApp` trait（Elm/TEA 模型）

当 `Span` / `PaneView` 在现有插件中验证稳定后，再视需要引入极简的 TEA 壳（`crates/ui/src/app.rs`）：

```rust
/// `update()` 返回给框架的副作用指令（数据与执行解耦）。
pub enum Effect {
    None,
    Redraw,
    Close,
    OpenFile { path: String, line: Option<i64>, col: Option<i64> },
    NotifyWarn(String),
}

/// 声明式 Neovim 双栏 TUI 应用协议。
pub trait TuiApp: 'static {
    type Msg: 'static;

    fn update(&mut self, msg: Self::Msg) -> Effect;
    fn view_left(&self) -> PaneView;
    fn view_right(&self) -> PaneView;
}
```

设计要点：
- **副作用通过 `Effect` 枚举返回**：`update()` 保持纯函数，不直接调 `mlua` 或 Neovim API，可直接单测所有按键与边界状态。
- **重入安全**：框架先借用 `AppData` 执行 `update()` 拿到 `Effect` 并**立即释放借用**，再执行 `Redraw` / `Close` / `OpenFile` 等 Neovim API 调用，从根源上杜绝 `cannot mutably borrow app data container` panic。
- **统一生命周期**：`WinClosed`、`VimResized`、`closing` 防重入标志和 buffer keymap 绑定全部收口在 `crates/ui` 中。

---

## 7. 不做的事情（边界）

为防止过度设计，以下能力**明确不纳入**本方案：

- 不实现自定义 `Flex` / `Grid` / `Constraint` 布局引擎；
- 不实现立即模式（Immediate Mode）每帧全量重建；
- 不实现跨平台独立终端后端（只面向 Neovim buffer/window）；
- 不一次性重写所有已有插件。

---

## 8. 渐进落地路线图

| 阶段 | 内容 | 涉及 crate | 验收方式 |
|---|---|---|---|
| **M1** | 新增 `crates/core/src/render.rs`（`Span` / `StyledLine` / `HighlightSpan` / `render_lines`）+ 单元测试 | `core` | `cargo test -p nvim_core_types`（含多字节 UTF-8、空 Span 用例） |
| **M2** | 新增 `crates/ui/src/renderer.rs`（`PaneView` / `apply_pane_view`），试点替换 `scratch` 与 `settings_ui` | `ui`、`scratch`、`settings_ui` | 删除对应手写 `col_start` / `make_hl` 代码；测试 + Neovim 实机验证 |
| **M3** | 将 `finder` 与 `tree` 迁移到 `StyledLine` / `apply_pane_view` | `finder`、`tree` | 明显减少 `// safe:` 高亮偏移转换；测试 + 实机验证 |
| **M4（按需）** | 抽取 `crates/ui/src/app.rs`（`TuiApp` + `Effect`），优先用于新开发的浮窗插件 | `ui` | 新插件 `update()` / `view()` 零 `mlua` 依赖且具备纯 Rust 单测 |

---

## 9. v2 演进方向：声明式布局与交互组件（`nui.nvim` 风格）

> 状态：**规划中（暂未开发）**  
> M1–M4 已解决「声明式文本高亮 + buffer 渲染 + 纯状态机运行时」，后续在此底座之上补齐**布局引擎（左右/上下/嵌套）**与**常用交互组件**，彻底替代插件内手写的浮窗坐标计算（如 `finder` 的 `open_prompt_above_left`）。

### 9.1 目录结构

```text
crates/ui/src/
├── lib.rs
├── renderer.rs          # 已有：PaneView / apply_pane_view（组件渲染底座）
├── app.rs               # 已有：TuiApp / Effect 运行时
├── layout.rs            # 纯 Rust 布局计算（Horizontal / Vertical / Fixed / Percent / Fill）
├── builder.rs           # ViewLayout 链式构建器（自动挂载组件与 VimResized/WinClosed）
└── components/
    ├── mod.rs
    ├── popup.rs         # 浮窗基座：边框、标题、按 WinRect 放置与 Resize/WinClosed 清理
    ├── input.rs         # 单行输入框：prompt / default / on_change / on_submit / on_cancel
    ├── menu.rs          # 可选中列表：复用 StyledLine + PaneView，on_move / on_select
    └── preview.rs       # 只读预览面板：复用 PaneView，filetype 高亮与行定位
```

### 9.2 纯 Rust 布局原语（`layout.rs`）

- 零 `mlua` 依赖，使用**显式栈 `Vec`** 计算嵌套布局（禁止递归，遵循 `AGENTS.md`）。
- 支持 `Direction::{Horizontal, Vertical}`（左右 / 上下）与 `Size::{Fixed(i64), Percent(f64), Fill}`。
- 浮点比例计算前统一做 `is_finite()` + `clamp(0.0, 1.0)` 校验，禁止不安全的 `as` 转换。

```rust
pub struct WinRect {
    pub row: i64,
    pub col: i64,
    pub width: i64,
    pub height: i64,
}

pub enum Direction {
    Horizontal, // 左右分栏
    Vertical,   // 上下分栏
}

pub enum Size {
    Fixed(i64),   // 固定行/列数（如 Input 固定 3 行）
    Percent(f64), // 比例（0.0..=1.0）
    Fill,         // 均分剩余空间
}
```

以 `finder`（上方输入框 + 下方左列表右预览）为例：

```rust
let root = Layout::vertical(1)
    .pane("input", Size::Fixed(3))
    .split(
        Size::Fill,
        Layout::horizontal(2)
            .pane("list", Size::Percent(0.45))
            .pane("preview", Size::Fill),
    );
let rects = root.compute(screen_rect); // 按 pane id 返回对应 WinRect
```

### 9.3 组件职责划分

| 组件 | 职责 | 关键能力 |
|---|---|---|
| **`Popup`** | 通用浮窗容器 | 边框、标题、按 `WinRect` 创建/更新、`WinClosed` / `VimResized` 自动清理 |
| **`Input`** | 可编辑单行输入框 | `prompt`、`default`、`on_change`、`on_submit`、`on_cancel` |
| **`Menu`** | 可选中列表 | 复用 `StyledLine` + `PaneView`、上下移动、`on_move`、`on_select` |
| **`Preview`** | 只读预览面板 | 复用 `PaneView`、`filetype` 自动检测与高亮、指定行定位 |

### 9.4 v2 渐进落地顺序

1. **V2-1**：实现 `crates/ui/src/layout.rs` + 纯 Rust 单元测试（左右/上下/嵌套/极小窗口边界）。
2. **V2-2**：实现 `crates/ui/src/components/popup.rs`。
3. **V2-3（已完成）**：实现 `input.rs` / `menu.rs` / `preview.rs` 与 `builder.rs`（`ViewLayout`），已完成 `finder` / `scratch` / `settings_ui` 全部迁移并移除旧 `split_float.rs`。
4. **V2-4**：按需将 `scratch` / `settings_ui` 切换到 `Layout` + `Menu` + `Preview`。

