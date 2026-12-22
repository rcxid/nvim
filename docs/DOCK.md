# `dock` 插件设计方案（v1）

> 状态：**已完成（v1）**  
> 目标：使用 Rust 重写全局底部状态栏（`laststatus = 3`），参考 Zed 底部状态栏的**三区域（信息区再分左右，共 4 槽）**结构，复用现有 `PluginSpec` + `settings.toml` + `:NvimCoreSettings` 体系，做到**展示内容、顺序与开关全部可配置、不写死在渲染逻辑里**，并支持左侧/右侧功能区鼠标点击触发插件动作。

---

## 1. 布局结构（参考 Zed）

```text
┌──────────┬──────────────────────────────────────────┬──────────┐
│ 左功能区 │           第二区域：信息区                │ 右功能区 │
│ left     │ info_left             %=      info_right │ right    │
├──────────┼──────────────────────────────────────────┼──────────┤
│  󰙅       │   main │ …/file.rs │ ▲1  NORMAL  42:8 rs│         │
└──────────┴──────────────────────────────────────────┴──────────┘
```

- **第一区域（`left_items`）**：功能区按钮（默认 `["tree"]`），支持点击触发。
- **第二区域（信息区）**：
  - **信息区左侧（`info_left_items`）**：默认 `["branch", "file", "diagnostics"]`
  - **信息区右侧（`info_right_items`）**：默认 `["mode", "cursor", "filetype"]`
- **第三区域（`right_items`）**：功能区按钮（默认 `["terminal"]`），支持点击触发。
- **对齐与边界**：
  - 始终保持 `laststatus = 3`（全局单条状态栏固定最底部，绝不出现在 `bottom` terminal 上方）。
  - 通过 `%@v:lua.xxx@...%X` 支持 Neovim 原生鼠标点击功能区按钮。
  - 聚焦 terminal / `tree` / 浮动窗口时，信息区仍回退展示当前 tabpage 的**编辑文件窗口**信息（`mode`、`file`、`diagnostics`、`filetype`、`cursor`），不显示 `term://...`。
  - 窄窗口或超长路径时，先对 `file` 执行 `pathshorten`，仍超宽则从左侧省略并加 `…`，同时在 `file` 前加 `%<` 截断标记，保证两侧功能区与 `NORMAL` 标签永不被裁切。

---

## 2. Crate 结构（遵循仓库插件规范）

```text
crates/plugins/dock/
├── Cargo.toml
└── src/
    ├── lib.rs     # DockPlugin + impl Plugin（NAME / schema / build）
    ├── config.rs  # PLUGIN_ID + keys + plugin_spec()
    ├── core.rs    # 纯 Rust：槽位编排、内置 item 注册表、路径缩短/左截断、转义 + 单元测试（零 mlua）
    └── ui.rs      # Neovim 交互：采集 mode/branch/buf/diag/cursor、渲染字符串、处理点击回调
```

完成后，`lua/config/statusline.lua` 简化为仅调用 `require("nvim_core").dock.setup()`（或直接由 `init.lua` 调用）。

---

## 3. 配置项（`PluginSpec`，接入 `:NvimCoreSettings`）

**列表中的 ID 决定显示哪些组件及其顺序，留空即隐藏该槽位：**

| `key` | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `left_items` | `StringList` | `["tree"]` | 第一区域（左功能区）组件列表 |
| `info_left_items` | `StringList` | `["branch", "file", "diagnostics"]` | 第二区域左侧（信息区）组件列表 |
| `info_right_items` | `StringList` | `["mode", "cursor", "filetype"]` | 第二区域右侧（信息区）组件列表 |
| `right_items` | `StringList` | `["terminal"]` | 第三区域（右功能区）组件列表 |
| `nerd_font` | `Bool` | `true` | 开启时渲染 Nerd Font 图标，关闭时回退为纯文本标签 |
| `separator` | `String` | `" "` | 信息区内部组件分隔符 |

---

## 4. 内置组件注册表（`DockItemSpec`）

在 `core.rs` 中用声明式注册表描述每个可用项（`kind` 区分 `Action` 与 `Info`），不把排列逻辑写死在渲染函数里：

### 4.1 功能项（`Action`，可点击）

| `id` | Nerd Font | 纯文本回退 | 点击动作 |
|---|---|---|---|
| `tree` | `󰙅` | `[Tree]` | `core.tree.toggle()` |
| `terminal` | `` | `[Term]` | `core.terminal.toggle()` |
| `finder` | `󰍉` | `[Find]` | `core.finder.find_files()` |
| `scratch` | `󱓧` | `[Scratch]` | `core.scratch.toggle_list()` |
| `settings` | `󰒓` | `[Config]` | `core.settings_ui.toggle()` |

### 4.2 信息项（`Info`）

| `id` | 说明 | 备注 |
|---|---|---|
| `mode` | 编辑模式标签（如 `NORMAL` / `INSERT` / `VISUAL` / `COMMAND`） | 区分模式高亮色（参考 Zed） |
| `branch` | 当前 Git 分支名 | 复用 `core.git.branch(cwd)`，缓存并按事件刷新 |
| `file` | 文件相对路径 + 状态标记（`+` / `RO`） | 支持 `pathshorten` + 左侧 `…` 截断 + `%<` |
| `diagnostics` | LSP 错误/警告计数（`E:n W:n`） | 零诊断时自动隐藏 |
| `filetype` | 当前文件类型 | 为空时自动隐藏 |
| `cursor` | 当前行列与百分比（如 `42:8 60%`） | terminal 聚焦时取编辑窗口光标 |

> 未知的 `id` 直接忽略，保证用户手动编辑 `settings.toml` 时不会报错或崩溃。

---

## 5. 高亮风格（参考 Zed，零第三方主题依赖）

- 基础背景/分隔：`StatusLine`、`WinSeparator`
- 模式徽章（按当前模式切换）：
  - `NORMAL`：`NvimCoreDockModeNormal`（柔和绿底深字）
  - `INSERT`：`NvimCoreDockModeInsert`（蓝）
  - `VISUAL` / `V-LINE` / `V-BLOCK`：`NvimCoreDockModeVisual`（紫）
  - `COMMAND`：`NvimCoreDockModeCommand`（黄）
  - `REPLACE`：`NvimCoreDockModeReplace`（红）
- 诊断：`DiagnosticError`、`DiagnosticWarn`
- 功能区激活态：当 `tree` 或 `terminal` 当前已打开时，对应图标高亮区分（可选）。

---

## 6. 依赖与边界

- **遵循 `AGENTS.md`**：零递归、零 tuple 返回、零不安全 `as`、零 `.unwrap()` / `.expect()`。
- **单向依赖**：`crates/plugins/dock` 仅依赖 `nvim_core_types`、`nvim_sdk`、`mlua`（不直接依赖其他业务插件，点击动作通过 Lua 回调调用 `nvim_core.<plugin>.<fn>()`）。
- **纯 Rust 单测**：槽位编排、未知 ID 忽略、Nerd Font / 纯文本切换、路径缩短与左侧截断、`%` 转义全部在 `core.rs` 覆盖单元测试。

---

## 7. 后续规划（v2，暂未开发）

- **插件自注册 hook**：在 `nvim_sdk::plugin::Plugin` 增加可选方法 `fn dock_items() -> Vec<DockItemSpec>`，让任意业务插件像 `schema()` 一样自动向 `dock` 声明可用按钮与信息项。
- **更多功能按钮**：`finder`、`git`、`scratch`、`settings` 等一键点击入口。
- **激活态指示**：`tree` / `terminal` 打开时图标高亮反馈。
- **Settings UI 增强**：在 `:NvimCoreSettings` 中支持直观勾选和调整 `left_items` / `info_left_items` / `info_right_items` / `right_items` 顺序。
