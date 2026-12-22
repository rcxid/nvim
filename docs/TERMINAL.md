# `terminal` 插件设计方案（v1）

> 状态：**已完成（v1）**  
> 目标：基于 Neovim 内置 `:terminal` 与 `nvim_ui`（`Popup` / `Confirm` / `Menu` / `Toast` / `WinRect`），实现零第三方依赖的轻量**多实例终端插件**，支持 **悬浮浮窗** 与 **编辑区下方分屏** 两种打开方式，区分 **隐藏** 与 **关闭**，并接入统一 `Settings` 配置体系。

---

## 1. Crate 结构（遵循当前插件规范）

```text
crates/plugins/terminal/
├── Cargo.toml
└── src/
    ├── lib.rs       # TerminalPlugin + impl Plugin（NAME / schema / build）
    ├── config.rs    # PLUGIN_ID + keys + plugin_spec()
    ├── core.rs      # 纯 Rust：shell 解析、实例列表/命名/激活状态管理 + 单元测试（零 mlua）
    ├── picker.rs    # 多实例选择弹窗（基于 ViewLayout + Menu，支持 <CR>/n/d/q/<Esc>）
    └── ui.rs        # Neovim 交互：Popup 悬浮/bottom 分屏与 winbar、隐藏/Confirm 关闭、滚轮守卫、VimLeavePre 清理
```

---

## 2. 配置项（`PluginSpec`，接入 `:NvimCoreSettings`）

| `key` | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `shell` | `String` | `""` | 自定义 shell 路径或名称（如 `/bin/zsh`、`/bin/fish`、`pwsh`）；**留空表示使用系统默认 shell**（Neovim `vim.o.shell` / `$SHELL`） |
| `mode` | `Enum(["float", "bottom"])` | `"float"` | 默认打开方式：悬浮窗口 / 编辑区下方分屏 |
| `toggle` | `Keymap` (`["n", "i", "t"]`) | `["<C-\\>"]` | 按默认模式切换显示 / 隐藏当前终端（跨模式秒开/秒隐藏） |
| `toggle_float` | `Keymap` (`["n"]`) | `["<leader>tf"]` | 以悬浮模式切换显示 / 隐藏当前终端 |
| `toggle_bottom` | `Keymap` (`["n"]`) | `["<leader>tb"]` | 以底部分屏模式切换显示 / 隐藏当前终端 |
| `float_width` | `Int` (`40..=100`) | `80` | 悬浮模式宽度百分比（相对屏幕） |
| `float_height` | `Int` (`30..=95`) | `75` | 悬浮模式高度百分比（相对屏幕） |
| `bottom_height` | `Int` (`5..=40`) | `14` | 底部分屏模式高度（行数） |
| `start_insert` | `Bool` | `true` | 打开或切回终端时自动进入终端输入模式 |

> 说明：shell 解析放在纯 Rust `core.rs` 中：若配置非空则优先使用；为空则回退到 Neovim `&shell`；再兜底 `/bin/sh`（Unix）或 `cmd.exe`（Windows）。

---

## 3. 两种打开方式

### 3.1 悬浮模式（`float`）
- 复用 `nvim_ui::layout::WinRect::centered` 与 `Popup`。
- 标题展示当前实例与 shell（如 `Terminal #1 (zsh) [1/2]`）。
- `VimResized` 自动重算居中尺寸。

### 3.2 编辑区下方模式（`bottom`）
- **布局约束**：只拆分**主编辑区窗口**（跳过 `tree` 侧边栏），使用 `belowright split` + `resize {bottom_height}`，保证 `tree` 始终保持在左侧全高。
- 若当前仅有 `tree` 窗口且无普通编辑窗，则先在右侧分出编辑区再在下方打开终端（由 `tree` 自身的宽度守卫保持 `tree` 宽度）。
- 窗口顶部通过 `winbar` 展示当前实例与 shell（如 `Terminal: term-1 (fish) [1/2]`），并在切换实例时同步更新。

### 3.3 滚轮历史保护
- `t` 模式下仅当存在历史输出（`w0 > 1`）时才允许 `<ScrollWheelUp>` 向上滚屏，无历史时为空操作，避免光标跑偏。
- `n` 模式下 `<ScrollWheelDown>` 滚回底部后自动 `startinsert` 回到 `t` 模式。

---

## 4. 多终端实例、隐藏与关闭

### 4.1 实例模型（`core.rs` 纯 Rust 管理）
- 每个实例记录：`id`（自增 `u64`）、`name`（默认 `term-1` / `term-2`）、`buf`（Neovim buffer id）、`shell`、`cwd`（默认 `getcwd()`）。
- 维护 `instances: Vec<TermInstance>` 与 `active_id: Option<u64>`：
  - 打开终端时若无实例，自动创建第 1 个；
  - 若已有实例，默认恢复 `active_id` 对应的实例。

### 4.2 隐藏 vs 关闭（核心语义）
- **隐藏（Hide）**：
  - **直接关闭窗口，不弹窗确认**，保留 terminal buffer 与运行中进程；
  - 下次打开时将同一个 buffer 挂回 `float` 或 `bottom`，历史输出与当前目录完整保留。
- **关闭（Close / Kill）**：
  - 复用 `nvim_ui::components::Confirm` 弹出二次确认（默认选中 `Cancel` 防误关）；
  - 确认后停止进程并 `bwipeout!` 对应 buffer，从 `instances` 移除；
  - 若仍有其他实例，自动将 `active_id` 切换到相邻实例（并可提示 `Toast::info`）；
  - 若是最后一个实例，同时关闭终端窗口。
- **进程自然退出（`TermClose`）**：
  - 用户在 shell 内输入 `exit` / `Ctrl-D` 后自动清理该实例与窗口（无需确认）。
- **退出 Neovim（`VimLeavePre`）**：
  - 自动关闭并清理**所有**存活的终端实例（不弹窗确认），避免孤儿进程残留。

### 4.3 多实例操作（v1 Lua API & 命令）
- `toggle()` / `toggle_float()` / `toggle_bottom()`：切换当前实例的显示/隐藏
- `new()` / `new_in(mode)`：新建一个终端实例并切换过去
- `next()` / `prev()`：在多个终端实例间循环切换
- `list()`：通过 `Menu` 浮窗列出所有实例（回车切换、`n` 新建、`d` 确认关闭）
- `hide()`：直接隐藏终端窗口（不销毁实例）
- `close()` / `close_active()`：弹出 `Confirm` 确认后关闭当前实例
- `close_all()`：关闭全部实例（`VimLeavePre` 自动调用）

---

## 5. 依赖与边界

- **遵循 `AGENTS.md`**：零递归、零 tuple 返回、零不安全 `as`、零 `.unwrap()` / `.expect()`。
- **工作目录**：v1 默认使用 Neovim `getcwd()`。
- **跨平台**：macOS 实机验证；Windows / Linux 默认 shell 回退逻辑写入 `core.rs` 单元测试。

---

## 6. 后续规划（v2，暂未开发）

- **跟随当前文件所在目录（`cwd_mode`）**：支持 `cwd` / `current_file` 配置切换。
- **实例重命名**：在 `picker.rs` 中支持按 `r` 重命名终端实例（如 `server` / `build` / `logs`）。
- **发送文本 / 命令到终端**：支持将当前行或选中文本发送到活跃终端执行。
- **透明度 / 边框定制**：对接 `Popup` 的 `winblend` 与 `border` 配置项。
- **终端内输出搜索**：便捷搜索当前终端历史输出。
