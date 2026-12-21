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
| Rust 工程结构 | **Cargo Workspace 多 crates** | 共享 `Cargo.lock`、`target/` 与 `[workspace.dependencies]`，各插件作为独立 `rlib` crate 解耦依赖。 |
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

## 7. 关键技术注意点

1. **单 `.so` 懒初始化**：顶层 `luaopen_nvim_core` 不在启动时初始化所有插件状态；通过返回子模块表或惰性加载，真正用到某个插件时再初始化。
2. **后台线程与 Neovim 线程安全**：后续插件若引入后台线程（如文件扫描、`git` 状态计算），**禁止在子线程直接调用 Lua 或 Neovim API**，必须通过 `vim.uv.new_async()` 唤醒主线程，再由主线程拉取结果并刷新 UI。
3. **macOS 动态库链接**：如编译阶段出现未定义 Lua 符号问题，在 `.cargo/config.toml` 中为 Darwin 目标配置 `-undefined dynamic_lookup`。

---

## 8. 分阶段路线图

- **Phase 1：工程骨架与链路验证（当前下一步）**
  - 初始化 `.gitignore`、`Cargo.toml` Workspace、`crates/core`、`crates/bridge`、`crates/comment`
  - 编写 `scripts/build.sh` 与 `scripts/build.bat`
  - 编写最小 `init.lua` 与 `comment` v1
  - 在 macOS 上通过 headless `nvim` 验证加载与注释切换功能
- **Phase 2：UI 基础层与首个带 UI 的插件**
  - 实现 `lua/ui/` 极简原语（浮窗/侧边栏、`extmark` 高亮、按键映射）
  - 开发 `crates/tree`（项目树）
- **Phase 3：能力扩展**
  - 在 `crates/core` 中引入共享异步任务/线程通知机制
  - 逐步开发 `crates/git` 及其他插件
- **Phase 4：跨平台验证**
  - 在 Linux 与 Windows 环境验证构建脚本与 `mlua` 链接流程
