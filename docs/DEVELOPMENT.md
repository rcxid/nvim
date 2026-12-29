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
    ├── bridge/                 # 唯一的 cdylib：MODULES 静态注册表 + debug
    ├── core/                   # 纯数据契约（PluginSpec / SettingKind / RenderLine / theme，零 mlua）
    ├── sdk/                    # 运行时 SDK（Rc<NvimApi> / to_lua_err / state_ref / settings / panel / dock）
    ├── ui/                     # 通用 UI 组件库（layout / builder / renderer / app / components，含 PagedList）
    └── plugins/                # 23 个业务插件（核心逻辑 + plugin_spec + Plugin trait 自注册）
        ├── accel_jk/           # j/k 长按加速
        ├── agent/              # AI Agent 面板（CLI 预设 / 历史 / 条件可见性）
        ├── autopairs/          # 自动括号引号配对
        ├── color/              # 行内 hex/rgb/hsl 颜色预览与转换
        ├── comment/            # 代码注释切换
        ├── crates/             # Cargo.toml 依赖版本提示与升级
        ├── dock/               # 最左侧图标栏 Dock
        ├── finder/             # 模糊文件搜索与 live_grep
        ├── git/                # Git M1–M5（gutter / hunk / blame / status·branch·log / diffview）
        ├── im/                 # macOS 零子进程输入法切换
        ├── indent_line/        # 轻量垂直缩进参考线
        ├── outline/            # 右侧 LSP 代码符号大纲侧边栏
        ├── rust/               # rust-analyzer 扩展动作
        ├── scratch/            # 持久化临时草稿管理
        ├── session/            # 会话记忆与分页选择器
        ├── settings_ui/        # 双栏 Settings 界面（支持 `/` 搜索与分组折叠）
        ├── tabline/            # 顶部标签页栏（支持溢出裁剪与悬停）
        ├── terminal/           # 浮动/底部集成终端
        ├── theme/              # 强类型主题引擎与 TOML 自定义主题
        ├── todo/               # TODO/FIXME/HACK/NOTE/PERF 高亮、跳转与项目列表
        ├── tree/               # 左侧项目文件树（含 Git 状态着色与 reveal 定位）
        ├── treesitter/         # 内置 Treesitter 管理与吸顶上下文（Sticky Scroll）
        └── which_key/          # 快捷键前缀提示浮窗（<leader> / g / [ / ]）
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

- Rust 侧插件通过 `Plugin::actions()` 自注册语义化动作回调（如 `"comment.toggle_line" -> fn(&Lua)`），并通过 `PluginSpec` 声明默认键位与 `modes`。
- `nvim_sdk::settings` 统一负责启动时与变更时的 `vim.keymap.del` / `vim.keymap.set`，并提供四层冲突检测（区分 `Error` 与 `Warn`）：
  1. **键位归一化**：先展开 `<leader>` / `<localleader>`，再经 `nvim_replace_termcodes` + `keytrans` 转为规范键序列比较（例如 `<C-s>` 与 `<c-s>`、`<leader>e` 与 `" e"` 视为同一键）。
  2. **插件内冲突（`Error` / `Plugin`）**：不同 `action_id` 在同一 `mode` 下绑定了相同的规范键位。
  3. **外部与默认映射冲突（`Warn` / `External`）**：通过 `nvim_get_keymap(mode)` 读取已注册的全局映射，排除 `nvim_core` 自身绑定的 `bound_keymaps` 后，检测是否覆盖用户自定义映射或 Neovim 默认 Lua 映射（如 `grn` / `gra` / `gcc` / `gc`）。
  4. **前缀重叠（`Warn` / `Prefix`）与内置高频键位（`Warn` / `BuiltIn`）**：同一 `mode` 下存在前缀关系（如 `<leader>f` 与 `<leader>ff`）会提示 `timeoutlen` 延迟；命中常见 C 内置高频键位（如 `j`/`k`/`d`/`y`/`<C-w>`/`<C-r>` 等）仅给出警告，不阻止保存。
- **Settings UI 与 `KeymapCapture` 实时提示**：
  - 左侧列表按严重等级着色（`Error` 使用 `DiagnosticError`，`Warn` 使用 `DiagnosticWarn`）。
  - 右侧详情按来源标注 `plugin` / `external` / `built-in` / `prefix`。
  - `KeymapCapture` 通过可选回调 `on_check` 在捕获按键时实时显示冲突提示（`crates/ui` 不耦合 `settings`）。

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
  - 已通过 `crates/bridge/src/nvim.rs`（缓存 `vim.api` / `vim.fn` / `vim.keymap` 句柄到 `mlua` `AppData`）迁入 Rust `crates/bridge/src/tree.rs`，`lua/config/tree.lua` 精简为 2 行薄壳（`return require("nvim_core").tree`）。
  - 左侧固定垂直分屏侧边栏（`topleft vsplit`，`winfixwidth = true`），第 1 行为可折叠根节点，仅对 Git 变更项着色（未修改文件与文件夹统一使用 `Normal`）。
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

## 12. `scratch` 插件规划（v1）

统一管理持久化磁盘临时文件（非 scratch buffer），方便随手记录片段、草稿、实验代码或排查日志，并基于 `nvim_ui` 的 `ViewLayout` + `Menu` + `Preview` 实现**左侧文件列表 + 右侧实时预览**。

- **存储路径**：`stdpath("data")/nvim_core/scratch/`（真实磁盘文件，可跨会话保留，不污染任何项目仓库）。
- **命名与文件类型记忆**：
  - 新建时打开基于 `nvim_ui` 的单浮窗（`ViewLayout::vertical`：`Input` + `Menu` + `Preview`），**统一自动命名**为 `scratch-YYYYMMDD-NNNNNN.<ext>`（从 `000000` 递增），不再支持用户自定义文件名；
  - `Input` 实时筛选配置项 `file_types`；若输入不在列表中的合法扩展名（如 `sql`、`py`、`sh`，自动去前导 `.` 与空白并规范为小写），`Menu` 顶部自动出现 `+ Create custom type: "<ext>"`；
  - 选中并回车创建时，若是新类型则**自动追加到 `file_types` 并持久化到 `settings.toml`**，下次新建自动出现在可选列表；
  - 底部 `Preview` 栏实时显示即将生成的文件名或非法输入错误提示。
- **Rust 侧（`crates/scratch` & `crates/core`）**：
  - `crates/core` 的 `SettingKind` 补充 `StringList` 变体（复用已有的 `SettingValue::StringList`），以便在 TOML 中原生存储字符串数组并在 Settings UI 中通过逗号分隔编辑。
  - 声明 `plugin_spec()`，自动接入 `:NvimCoreSettings`：
    - `new`（`Keymap`，`modes: ["n"]`，默认 `["<leader>sn"]`）：快速新建并打开临时文件。
    - `list`（`Keymap`，`modes: ["n"]`，默认 `["<leader>sl"]`）：打开临时文件双栏列表/预览浮窗。
    - `default_ext`（`String`，默认 `"md"`）：默认值/兜底扩展名。
    - `file_types`（`StringList`，默认 `["md", "txt", "lua", "rs", "json", "toml"]`）：可选文件类型列表，用户新输入的类型会自动追加保存。
    - `preview_lines`（`Int`，`min: 20`、`max: 500`，默认 `200`）：右侧预览最多读取的行数。
  - 提供纯 Rust 文件管理逻辑（零新增外部依赖，使用 `std::fs`）：
    - `create_file(dir, name_or_empty, default_ext)`：创建目录与空文件并返回路径（避免覆盖已有同名文件时给出清晰错误）。
    - `list_files(dir)`：按**最近修改时间倒序**返回文件元数据 `{ path, name, size, modified_secs }`。
    - `read_preview(path, max_lines)`：读取前 `max_lines` 行用于右侧预览（限制体积，避免大文件卡顿）。
    - `delete_file(dir, path)`：校验在 `dir` 内后删除。
- **Bridge 侧（`crates/bridge/src/scratch.rs`）**：
  - 沿用方案 A，新增 `scratch.rs` 并在 `MODULES` 注册表中追加 `scratch`（含 `schema: Some(nvim_scratch::plugin_spec)`），自动获得懒加载与 Settings Schema。
- **UI 交互（`crates/plugins/scratch/src/ui.rs`）**：
  - **快速新建**：`ViewLayout::vertical(2)`（上方 `Input` 筛选/输入新扩展名，中间 `Menu` 选择文件格式，底部 `Preview` 实时预览自动生成的文件名 `scratch-YYYYMMDD-NNNNNN.<ext>`）→ `<CR>` 创建并打开（新扩展名自动回写 `settings.toml`）；`<C-n>/<C-p>/<Down>/<Up>` 切换选项，`<Esc>/<C-c>` 取消。
  - **列表与预览浮窗**：基于 `nvim_ui` 的 `ViewLayout::horizontal` + `Menu` + `Preview`：
    - 左侧：显示所有临时文件（文件名 + 大小/时间摘要），光标移动（`CursorMoved`）自动刷新右侧预览。
    - 右侧：实时展示当前选中文件的前 `preview_lines` 行内容（并按扩展名设置 `filetype`，享受语法高亮）。
    - 按键：
      - `<CR>`：关闭浮窗并在主编辑窗口打开选中文件
      - `n`：在列表内直接新建临时文件并刷新
      - `d`：二次确认后删除选中临时文件并刷新列表
      - `r`：重命名选中临时文件（后续 v2 或顺手支持）
      - `q` / `<Esc>`：关闭浮窗
  - 命令：`:NvimCoreScratchNew`、`:NvimCoreScratchList`。
- **后续 v2 可扩展**：按扩展名/内容搜索过滤、重命名、清理过期临时文件、固定/星标常用草稿。

---

## 13. `finder` 插件规划（v1）

极简全局模糊文件搜索器（类似精简版 Telescope），基于 `nvim_ui` 的 `ViewLayout` + `Input` + `Menu` + `Preview` 展示搜索框、搜索结果与文件内容预览。

- **Rust 侧（`crates/finder`）**：
  - 声明 `plugin_spec()`，自动接入 `:NvimCoreSettings`：
    - `files`（`Keymap`，`modes: ["n"]`，默认 `["<leader>ff"]`）：打开模糊文件搜索。
    - `grep`（`Keymap`，`modes: ["n"]`，默认 `["<leader>fg"]`）：打开全局内容搜索。
    - `max_results`（`Int`，`min: 10`、`max: 500`，默认 `100`）：最多显示的匹配结果数。
    - `preview_lines`（`Int`，`min: 20`、`max: 500`，默认 `200`）：右侧预览最多读取的行数。
    - `show_hidden`（`Bool`，默认 `false`）：是否包含隐藏文件（始终跳过 `.git`、`target`、`node_modules`）。
    - `skip_binary`（`Bool`，默认 `true`）：跳过二进制/非 UTF-8 文件预览。
  - 使用**显式栈迭代 DFS**（严格禁止递归）收集项目文件相对路径。
  - 实现轻量模糊匹配打分（大小写不敏感子序列匹配，对前缀、连续命中、路径分隔边界与文件名命中加分），按 `(score desc, len asc, path asc)` 排序。
  - 实现 `grep_files` 逐行大小写不敏感内容搜索（自动跳过二进制文件，达到 `max_results` 立即停止）。
  - 打开浮窗时扫描一次磁盘文件列表，输入查询词时纯内存/流式即时过滤。
- **Bridge 侧（`crates/bridge/src/finder.rs`）**：
  - 沿用方案 A，暴露 `collect`、`match_files`、`grep_files`、`preview`，并在 `MODULES` 注册表中追加 `finder`。
- **Lua 侧（`lua/config/finder.lua`）**：
  - 已迁入 Rust `crates/plugins/finder`（`ViewLayout` + `Input` + `Menu` + `Preview`），通过 `nvim_core.finder` 按需加载。
  - 内容搜索模式下右侧预览自动滚动并高亮命中行，`<CR>` 打开文件后直接跳到对应 `line, col`。
  - 按键：输入即过滤、`<C-n>`/`<C-p>`/`<Down>`/`<Up>` 上下选择、`<CR>` 在主编辑窗口打开、`<Esc>`/`<C-c>` 关闭。
  - 命令：`:NvimCoreFinderFiles`、`:NvimCoreFinderGrep`。
- **后续 v3 可扩展**：匹配字符高亮、`.gitignore` 过滤、正则搜索。

---

## 14. `statusline` 规划（v1）

极简原生全局状态栏（`laststatus = 3`），遵循项目当前最佳平衡点：**高频渲染逻辑留在极简 Lua（`lua/config/statusline.lua`），Git 分支读取复用 Rust `crates/git`**。

### 14.1 布局设计

```text
 NORMAL │ main │ crates/git/src/lib.rs +                     E:0 W:1 │ rust │ 42:12  58%
```

- **左侧**：
  - 当前模式标签（`NORMAL` / `INSERT` / `VISUAL` / `V-LINE` / `V-BLOCK` / `REPLACE` / `COMMAND` / `TERMINAL`）
  - Git 分支名（非 Git 仓库自动隐藏；仅在切换目录、聚焦窗口或保存文件时刷新缓存，重绘零 IO）
  - 当前文件名（相对路径或 `:t`）+ 修改标记 `+` + 只读标记 `RO`
- **右侧**：
  - LSP 诊断计数（仅当存在 `ERROR` / `WARN` 时显示 `E:n` / `W:n`，使用 `DiagnosticError` / `DiagnosticWarn` 高亮）
  - 文件类型（`bo.filetype`，为空时隐藏）
  - 光标位置与滚动进度（`%l:%c  %p%%`）

### 14.2 Rust 侧（`crates/git` & `crates/bridge/src/git.rs`）

- 新增 `current_branch(dir: &str) -> Option<String>`：
  - 优先向上查找 `.git/HEAD` 直接解析 `ref: refs/heads/<branch>`（或 detached HEAD 短 hash），**零子进程开销、跨平台、不依赖 `git` 命令**；
  - 在 `crates/bridge/src/git.rs` 暴露 `git.branch(dir)`。
- 注意：查找父目录 `.git` 严格使用 `while` 循环（遵守 `AGENTS.md` 禁止递归规范）。

### 14.3 Lua 侧（`lua/config/statusline.lua`）

- 设置 `vim.o.laststatus = 3`（全局单条状态栏，配合 `tree` 侧边栏更整洁）与 `vim.o.showmode = false`（避免命令行重复显示模式）。
- 仅使用 Neovim 原生高亮组（`StatusLine`、`DiagnosticError`、`DiagnosticWarn`、`Comment` 等），自动跟随当前主题。
- 缓存分支名，在 `VimEnter`、`DirChanged`、`FocusGained`、`BufWritePost` 时刷新。
- 启动时在 `init.lua` 调用 `require("config.statusline").setup()`。

### 14.4 后续可扩展

- 接入 Settings UI 开关（如是否显示 Git 分支 / 诊断 / 相对路径 vs 文件名）。
- 在状态栏显示已附加的 LSP client 名称。

---

## 15. 关键技术注意点

1. **单 `.so` 懒初始化与模块注册表**：`crates/bridge/src/lib.rs` 通过编译期静态注册表 `const MODULES: &[ModuleEntry]` 与 `ModuleEntry::of::<P: Plugin>()` 统一维护子模块名称、`build(lua)` 工厂函数和可选的 `schema`（`PluginSpec`）提供函数；`__index` 元表与 `settings` schema 收集均直接复用该表，新增插件只需实现 `nvim_sdk::plugin::Plugin` 并追加 1 项即可自动接入懒加载与 Settings UI。带配置的插件在 `src/lib.rs` 定义单一常量 `pub const PLUGIN_ID: &str`，供 `plugin_spec()` 与 `Plugin::NAME` 复用，内部统一通过 `XxxPlugin::settings(lua)` 读写配置（零堆分配、避免硬编码 `plugin_id`）。
2. **轻量 `NvimApi` 封装（不依赖 `nvim-oxi`）**：`crates/sdk/src/nvim.rs` 将高频 `vim.api` / `vim.fn` / `vim.keymap` / `vim.filetype` / `vim.ui` 函数缓存在 `mlua` `AppData` 中（以 **`Rc<NvimApi>`** 存放：Neovim Lua 状态严格单线程，返回 `Rc::clone` 只需一次非原子引用计数 +1，比逐个 clone 句柄或使用 `Arc` 更轻，且能立即释放 `AppDataRef` 借用避免重入回调 panic），零 C ABI 耦合；全部浮窗插件已迁移至 `nvim_ui` 的 `ViewLayout` + `Popup` / `Input` / `Menu` / `Preview`（旧 `split_float` 已移除），`settings` 直接用 `toml` 读写 `settings.toml` 消除 Rust→Lua→Rust 往返。
3. **后台线程与 Neovim 线程安全**：后续插件若引入后台线程（如文件扫描、`git` 状态计算），**禁止在子线程直接调用 Lua 或 Neovim API**，必须通过 `vim.uv.new_async()` 唤醒主线程，再由主线程拉取结果并刷新 UI。
4. **macOS 动态库链接**：如编译阶段出现未定义 Lua 符号问题，在 `.cargo/config.toml` 中为 Darwin 目标配置 `-undefined dynamic_lookup`。
5. **插件上下文封装 `PluginCtx<'a, P>`（规划中，暂未开发）**：严禁在全局静态变量或 `AppData` 中缓存 `&Lua`（`&Lua` 非 `'static`，会引入 `unsafe`、悬垂指针风险及并发单测问题），应继续显式传递生命周期受限的 `&Lua`。后续若 `tree` / `finder` 等大插件内部透传 `lua` 过于繁琐，可在 `nvim_sdk` 增加零开销泛型 `PluginCtx<'a, P: Plugin>`（包装 `&'a Lua` 与 `PhantomData<P>`，提供 `settings()` / `api()` / `state_ref()` / `state_mut()`）：
   - 通用场景：插件内使用 `type Ctx<'a> = PluginCtx<'a, XxxPlugin>;`，普通函数接收 `ctx: &Ctx<'_>`（受孤儿规则限制，不可直接 `impl PluginCtx<'_, XxxPlugin>`）。
   - 方法链场景：大插件可在自身 `lua.rs` 内定义私有 `struct XxxCtx<'a>` 包裹 `lua` 或 `PluginCtx`，将业务方法挂到 `impl XxxCtx<'_>` 上，回调入口统一构造一次即可。

---

## 16. 分阶段路线图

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
  - **Step 3C（已完成）**：开发 `crates/git` v1（状态解析 + 目录冒泡 + 集成进 `tree`）
  - **Step 3D（已完成）**：开发 `crates/scratch` v1（持久化临时文件管理 + 双栏列表/预览浮窗）
  - **Step 3E（已完成）**：开发 `crates/finder` v1/v2（全局模糊文件搜索 + `live_grep` + 实时预览）
  - **Step 3F（已完成）**：通过 `Rc<NvimApi>` 将全部插件与 UI 状态收口至 Rust，清理 Lua 转发壳（2,283 → 330 行）
  - **Step 3G（规划中）**：极简原生 `statusline` + `crates/git` 无子进程 `current_branch`
  - 在 `crates/core` 中引入共享异步任务/线程通知机制（按需将大仓库 `git status` 移至后台线程）
- **Phase 4：跨平台验证**
  - 在 Linux 与 Windows 环境验证构建脚本与 `mlua` 链接流程
