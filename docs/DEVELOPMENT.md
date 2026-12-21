# Neovim 配置与 Rust 插件开发规划

## 1. 项目定位

本项目用于维护个人 Neovim 配置与自研插件：

- **零第三方插件**：不引入 `lazy.nvim` 等外部插件管理器，依赖 Neovim 原生能力与自研代码。
- **配置层**：使用 Neovim Lua API（`init.lua` + `lua/`）。
- **插件层**：使用 Rust 开发并通过 `mlua` 编译为动态链接库，供 Lua 直接 `require`。
- **目标平台**：脚本层面支持 macOS、Linux、Windows；**开发阶段仅在 macOS 上测试验证**。
- **当前环境基线**：`NVIM v0.13.0` / `LuaJIT 2.1`。

---

## 2. 关键架构决策

| 维度 | 决策 | 说明 |
| :--- | :--- | :--- |
| 插件管理 | **不使用插件管理器** | 直接基于 Neovim 原生 `runtimepath`；通过 `autocmd`、`user_command`、`keymap` 实现按需懒加载（Neovim 0.13 亦内置 `vim.pack`）。 |
| UI 方案 | **Rust 核心逻辑 + 薄 Lua 原生 UI** | `ratatui` / `crossterm` 等终端 TUI 库会抢占终端，不能直接在动态库中渲染到 Neovim 界面；由 Lua 封装 `nvim_open_win`、`nvim_buf_set_lines`、`extmark` 等原生 API，天然继承配色、字体、缩放与编辑操作。 |
| Lua 绑定 | **`mlua`** | 使用 `features = ["luajit", "module"]`（不启用 `vendored`），不强耦合特定 Neovim C API/ABI 版本。 |
| 模块/动态库命名 | **`nvim_core`** | 统一使用下划线命名，避免连字符在 `luaopen_nvim_core` 符号与 `require("nvim_core")` 中的兼容问题。 |
| Rust 工程结构 | **Cargo Workspace 多 crates** | `edition = "2024"`、`members = ["crates/*"]`，共享 `Cargo.lock`、`target/` 与 `[workspace.dependencies]`，各插件作为独立 `rlib` crate 解耦依赖。 |
| 动态库策略 | **单动态链接库（聚合 `cdylib`）** | 只有一个 `bridge` crate 输出 `cdylib`，避免多个 `.so` 重复打包 Rust std / `mlua`；方便插件间（如 `tree` 与 `git`）直接 Rust 内部通信和共享线程池。 |
| 构建工具 | **`.sh` + `.bat` 脚本** | macOS / Linux 使用 Shell 脚本，Windows 使用 Batch 脚本，不使用 `Makefile`。 |
| 配置接入 | **软链接** | 将仓库目录软链接至 `~/.config/nvim`（Windows 下对应 `XDG_CONFIG_HOME` / `mklink`）。 |
| Git 管理 | **忽略编译产物** | `target/`、`lua/*.so`、`lua/*.dll`、`lua/*.dylib` 等加入 `.gitignore`。 |

---

## 3. 规划目录结构

```text
/Users/vision/code/nvim/
├── .gitignore
├── Cargo.toml                  # Workspace 定义与公共依赖版本
├── init.lua                    # Neovim 入口（options / keymaps / autocmds）
├── docs/
│   └── DEVELOPMENT.md          # 本开发规划文档
├── scripts/
│   ├── build.sh                # macOS / Linux 构建与拷贝产物脚本
│   └── build.bat               # Windows 构建与拷贝产物脚本
├── lua/
│   ├── config/                 # 纯 Lua 配置模块
│   ├── ui/                     # 后续按需抽象的薄 Lua 原生 UI 组件
│   └── nvim_core.so            # 构建产物（Windows 为 .dll，已被 .gitignore 忽略）
└── crates/
    ├── bridge/                 # 唯一的 cdylib：mlua 入口，聚合导出各插件模块
    ├── core/                   # 公共类型与工具（数据结构、错误处理、异步通道等）
    ├── comment/                # rlib：代码注释插件（首个验证插件）
    ├── session/                # rlib：会话记忆插件（自动保存/恢复）
    ├── tree/                   # rlib：项目文件树插件（后续）
    └── git/                    # rlib：Git 插件（后续）
```

---

## 4. 跨平台构建约定

| 平台 | 脚本 | Cargo 默认产物 | 目标位置 | 备注 |
| :--- | :--- | :--- | :--- | :--- |
| macOS | `scripts/build.sh` | `target/release/libnvim_core.dylib` | `lua/nvim_core.so` | LuaJIT 默认查找 `.so`，构建脚本需复制/软链为 `.so`；开发阶段重点测试 |
| Linux | `scripts/build.sh` | `target/release/libnvim_core.so` | `lua/nvim_core.so` | 去除 `lib` 前缀后复制/软链至 `lua/` |
| Windows | `scripts/build.bat` | `target/release/nvim_core.dll` | `lua/nvim_core.dll` | `mlua` 的 `module` 模式链接 LuaJIT 符号时，Windows 通常需额外指定 `lua51.lib` 导入库 |

---

## 5. UI 设计原则（演进式）

目前插件数量多且 UI 复杂度尚未最终确定，前期不提前造大而全的 TUI 框架，遵循**数据与渲染分离**：

- 无/弱 UI 插件（如 `comment`）：Rust 只负责文本计算与编辑区间，Lua 直接应用到 buffer。
- 列表/树/状态类插件（如 `tree`、`git`）：Rust 输出结构化行数据（文本 + 高亮 spans + 行元数据），Lua 层 `lua/ui/` 负责打开窗口、写入 buffer、设置 `extmark` 与绑定按键。
- 等完成第一个带 UI 的插件后，再根据真实复用需求沉淀通用 UI 模块。

---

## 6. 首个插件规划：`comment`（v1）

用于打通 `Lua -> mlua (.so) -> Rust Workspace` 全链路。

- **第一版范围**：
  - 仅实现**行注释切换（toggle）**。
  - 支持 Normal 模式当前行。
  - 支持 Visual 模式多行选区。
- **注释符来源**：由 Lua 读取 Neovim 原生 `vim.bo.commentstring` 后传递给 Rust，零配置兼容大多数语言。
- **后续可扩展**：块注释、自定义语言规则、空白行处理策略等。

---

## 7. Settings 插件架构规划（Schema 驱动）

采用**声明式 Schema 驱动**的设计：业务插件只声明自身可配置项（能力、类型、默认值），`setting` 插件负责读取 Schema、渲染交互界面、冲突检测、持久化与通知生效，两者完全解耦。

### 7.1 职责分层

- **业务插件（`crates/comment`、`tree`、`git` 等）**：声明 `PluginSpec`（配置项、类型、默认值），不关心 UI 渲染和存储位置。
- **公共契约层（`crates/core`）**：定义 `SettingKind`、`SettingValue`、`SettingItem`、`PluginSpec`。
- **聚合层（`crates/bridge`）**：收集各插件 `PluginSpec`，暴露给 Lua，并提供 TOML ↔ JSON 转换能力（如 `toml_to_json`）。
- **`setting` 插件（Lua UI + 配置管理）**：合并默认值与用户覆盖配置、渲染浮窗 UI、应用键位绑定与冲突检测、写回配置。

### 7.2 核心契约（`crates/core`）

- `SettingKind`（决定 UI 渲染控件与编辑交互）：
  - `Bool`：开关 `[x] / [ ]`
  - `String`：文本输入
  - `Int { min, max }`：整数输入/校验
  - `Enum { options }`：选项切换/列表
  - `Keymap { modes }`：快捷键绑定（支持单个或多个等价键位，例如 `["<C-/>", "<C-_>"]`）
- `SettingItem`：`key`、`label`、`description`、`kind`、`default`
- `PluginSpec`：`id`、`name`、`settings`
- 全局配置键约定：`"<plugin.id>.<item.key>"`（例如 `comment.toggle_line`）。

### 7.3 快捷键（Keymap）解耦与冲突检测

- Lua 侧插件只注册**语义化动作回调**（如 `"comment.toggle_line" -> handler`），不再在 `keymaps.lua` 中硬编码绑定。
- Rust 侧在 `PluginSpec` 中声明默认键位与 `modes`。
- `setting` 插件统一负责启动时与变更时的 `vim.keymap.del` / `vim.keymap.set`，并可免费提供同 `mode` 下的**键位冲突检测**。

### 7.4 配置文件路径与格式

- **存储路径**：`stdpath("data")/nvim_core/settings.toml`（本地隔离，不污染 Git 仓库）。
- **格式**：TOML，按插件分节，仅保存与默认值不同的覆盖项（sparse override）：

```toml
[plugins.comment]
toggle_line = ["<C-/>", "<C-_>"]
pad_space = true
```

- **合并优先级**：插件默认值 < `settings.toml` 用户配置 < 运行时修改（立即生效并落盘）。
- **Lua 侧读写**：`nvim_core` 提供 `toml_to_json`（及后续按需补充的 `json_to_toml` / 写回辅助方法），Lua 侧通过 `vim.json.decode` 读取。

### 7.5 UI 交互与编辑方式

- 采用极简双栏浮窗（左侧插件与配置项列表，右侧详情/状态/提示）。
- **快捷键编辑（前期）**：采用**字符串输入**（如 `<C-/>`，支持多键），稳定后再评估实时按键捕获。
- 其他控件：`Bool` 直接切换、`Enum` 切换/选择、`String`/`Int` 使用 `vim.ui.input`、`r` 重置为默认值。

---

## 8. `session` 插件规划（v1）

基于 Neovim 原生 `:mksession!` / `:source`，按工作目录记忆并自动恢复上次打开的文件与窗口布局。

- **存储路径**：`stdpath("data")/nvim_core/sessions/<slug>-<hash>.vim`（跨平台规范化 `cwd` 路径并生成唯一文件名，不污染项目目录）。
- **Rust 侧（`crates/session`）**：
  - 实现 `plugin_spec()`，自动接入 Settings UI（无需改动 UI 代码）：
    - `auto_save`（`Bool`，默认 `true`）：退出前自动保存当前会话。
    - `auto_restore`（`Bool`，默认 `true`）：无参数启动 `nvim` 时自动恢复会话。
    - `min_buffers`（`Int`，`min: 1`，默认 `1`）：至少打开指定数量的真实文件 buffer 才保存，避免空会话覆盖原有记忆。
  - 实现 `session_file_name(cwd)`（路径规范化 + FNV-1a 64-bit hash + 可读目录名 slug）。
- **Lua 侧（`lua/config/session.lua`）**：
  - 监听 `VimEnter`（无参数且非 stdin/headless 时自动恢复）与 `VimLeavePre`（保存前关闭浮窗，排除临时 buffer）。
  - 调整 `sessionoptions` 为 `buffers,curdir,folds,tabpages,winsize,winpos`（去掉易污染配置的 `options`）。
  - 提供用户命令：`:NvimCoreSessionSave`、`:NvimCoreSessionRestore`、`:NvimCoreSessionDelete`。

---

## 9. `tree` 插件规划（v1）

IDE 左侧项目文件浏览器，延续 **Rust 目录扫描 + 薄 Lua 侧边栏 UI + Settings Schema** 架构。

- **Rust 侧（`crates/tree`）**：
  - 声明 `plugin_spec()`，自动接入 `:NvimCoreSettings`：
    - `toggle`（`Keymap`，`modes: ["n"]`，默认 `["<leader>e"]`）
    - `width`（`Int`，`min: 18`、`max: 80`，默认 `30`）
    - `show_hidden`（`Bool`，默认 `false`）
  - 使用 `std::fs` 实现跨平台目录扫描与排序（目录在前、文件在后、忽略大小写按名称字典序），根据 `expanded_dirs` 输出扁平树节点列表 `{ path, name, depth, is_dir, expanded }`。
- **Bridge 侧（`crates/bridge/src/tree.rs`）**：
  - 新增 `tree.rs` 并在 `MODULES` 注册表中追加 1 项，自动获得懒加载与 Settings Schema。
- **Lua 侧（`lua/config/tree.lua`）**：
  - 左侧固定垂直分屏侧边栏（`topleft vsplit`，`winfixwidth = true`），高亮跟随当前主题。
  - 按键：`<CR>` / `l` 展开折叠或打开文件、`h` 折叠或跳父目录、`H` 临时切换隐藏文件、`R` 刷新、`q` 关闭。
  - 命令：`:NvimCoreTree`（切换打开/关闭）。
- **后续 v2 可扩展**：文件增删改重命名、`.gitignore` 过滤、Git 状态着色。

---

## 10. `git` 插件规划（v1）与 `tree` 集成

零新增外部依赖，通过系统 `git status --porcelain=v1 -z --untracked-files=all` 获取仓库状态，并在 `bridge` 层直接组合进 `tree.list(...)`（`crates/tree` 与 `crates/git` 保持互不依赖）。

- **Rust 侧（`crates/git`）**：
  - 解析 NUL 分隔的 `XY` 状态码，处理重命名记录（`R` / `C` 跳过旧路径）。
  - 优先级归并：`Conflict (U)` > `Modified (M)` > `Deleted (D)` > `Untracked (?)` > `Added (A)`。
  - **目录状态冒泡**：将变更文件的状态向上冒泡至所有父目录（折叠目录也能显示子项改动）。
  - 非 Git 仓库或 `git` 命令失败时安静返回空结果，不影响 `tree`。
- **Bridge 侧**：
  - 新增 `crates/bridge/src/git.rs` 并在 `MODULES` 注册表中追加 `git`（暴露 `status(root)`）。
  - 更新 `crates/bridge/src/tree.rs`：开启 `git_status` 时调用 `nvim_git::repo_status(root)`，为每个节点附加 `git_status` 字段。
- **Lua 侧（`lua/config/tree.lua`）**：
  - `crates/tree` 新增 `git_status` 设置项（`Bool`，默认 `true`），自动接入 `:NvimCoreSettings`。
  - 使用 Neovim 原生高亮组展示状态徽标（`M` → `DiagnosticWarn`，`A`/`?` → `DiagnosticOk`，`D`/`U` → `DiagnosticError`）。
  - `BufWritePost` 时若 `tree` 打开着则自动刷新。

---

## 11. 原生 LSP 配置（极简版）

基于 `NVIM v0.13.0` 原生能力（零第三方插件），配置位于 `lua/config/lsp.lua`：

- **Server 管理**：使用 `vim.lsp.config` + `vim.lsp.enable`，仅启用本机已安装的 server（当前预配 `rust_analyzer`、`lua_ls`）。
  - `rust_analyzer` 默认配置 `rustfmt.extraArgs = { "+nightly" }`，与仓库 `rustfmt.toml` 保持一致。
  - `lua_ls` 已预配 `LuaJIT` 与 `vim.env.VIMRUNTIME`，安装 `lua-language-server` 后自动生效。
- **补全与诊断**：`LspAttach` 时启用 `vim.lsp.completion.enable(..., { autotrigger = true })`；诊断开启 `virtual_text` 与 `severity_sort`。
- **快捷键**：在 Neovim 内置 `K`、`grn`、`gra`、`grr`、`gri` 基础上补充 `gd`、`gD`、`<leader>f`（格式化）、`<leader>d`（诊断浮窗）。
- **后续完善**：可按需增加保存自动格式化选项、Inlay Hints 开关、接入更多语言 server（如 `lua-language-server`、`pyright`、`gopls`）或将部分开关接入 Settings UI。

---

## 12. 关键技术注意点

1. **单 `.so` 懒初始化与模块注册表**：`crates/bridge/src/lib.rs` 通过编译期静态注册表 `const MODULES: &[ModuleEntry]` 统一维护子模块名称、`build(lua)` 工厂函数和可选的 `schema`（`PluginSpec`）提供函数；`__index` 元表与 `settings.schemas_json()` 均直接复用该表，新增插件只需追加 1 项即可自动接入懒加载与 Settings UI。
2. **后台线程与 Neovim 线程安全**：后续插件若引入后台线程（如文件扫描、`git` 状态计算），**禁止在子线程直接调用 Lua 或 Neovim API**，必须通过 `vim.uv.new_async()` 唤醒主线程，再由主线程拉取结果并刷新 UI。
3. **macOS 动态库链接**：如编译阶段出现未定义 Lua 符号问题，在 `.cargo/config.toml` 中为 Darwin 目标配置 `-undefined dynamic_lookup`。

---

## 13. 分阶段路线图

- **Phase 1：工程骨架与链路验证（已完成）**
  - 初始化 `.gitignore`、`Cargo.toml` Workspace（Rust 2024、`crates/*`）、`crates/core`、`crates/bridge`、`crates/comment`
  - 编写 `scripts/build.sh` 与 `scripts/build.bat`
  - 编写最小 `init.lua` 与 `comment` v1（快捷键 `<C-/>` / `<C-_>`）
  - 在 macOS 上通过 headless `nvim` 验证加载与注释切换功能
- **Phase 2：UI 基础层与 Settings 插件（已完成）**
  - 在 `crates/core` 中定义 `SettingKind` / `SettingItem` / `PluginSpec` 契约
  - 在 `crates/bridge` 中提供 `toml_to_json` / `json_to_toml` / `schemas_json`
  - 将 `comment` 接入 `PluginSpec` 与 action 注册
  - 实现 `lua/ui/split_float.lua` 极简双栏浮窗原语与 `lua/config/settings_ui.lua`（含键位重绑与冲突检测）
- **Phase 3：更多业务插件与能力扩展（进行中）**
  - **Step 3A（已完成）**：开发 `crates/session`（会话记忆插件 v1）并接入 Settings Schema
  - **Step 3B（已完成）**：开发 `crates/tree`（左侧项目文件树 v1）并接入 Settings Schema
  - **Step 3C（当前）**：开发 `crates/git` v1（状态解析 + 目录冒泡 + 集成进 `tree`）
  - 在 `crates/core` 中引入共享异步任务/线程通知机制（按需将大仓库 `git status` 移至后台线程）
- **Phase 4：跨平台验证**
  - 在 Linux 与 Windows 环境验证构建脚本与 `mlua` 链接流程
