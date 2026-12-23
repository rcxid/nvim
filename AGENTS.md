# Project Development Rules (`AGENTS.md`)

## 1. 项目概览

- 个人 Neovim 配置与自研插件仓库，**零第三方插件**。
- 配置层使用 Neovim Lua API（`init.lua`、`lua/`）。
- 插件层使用 Rust（`edition = "2024"`）+ `mlua`（`features = ["luajit", "module"]`）编译为单个聚合动态库 `nvim_core`。
- 详细架构规划见 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。

## 2. Rust Workspace 与依赖细则

1. **Workspace 成员定义**：根 `Cargo.toml` 显式列出基础设施 crate 与 `crates/plugins/*`（`members = ["crates/bridge", "crates/core", "crates/sdk", "crates/ui", "crates/plugins/*"]`）。
   - `crates/core`：纯数据契约（零 `mlua` 依赖）。
   - `crates/sdk`：运行时 SDK（`Rc<NvimApi>`、`to_lua_err`、`state_ref`/`state_mut`、`settings` 存储与 TOML 读写）。
   - `crates/ui`：通用 UI 组件库（`layout` / `builder` / `renderer` / `app` / `components`）。
   - `crates/plugins/*`：各业务插件（核心逻辑 + `plugin_spec()` + `lua` 导出高内聚）。
   - `crates/bridge`：唯一 `cdylib` 入口，负责 `MODULES` 注册表、`debug` 工具与 `nvim_core.so` 导出。
2. **依赖版本声明**：
   - 在根 `Cargo.toml` 的 `[workspace.dependencies]` 中统一声明依赖版本。
   - **必须使用完整版本号 `x.y.z`**（例如 `"1.0.230"`，不要写成 `"1"` 或 `"1.0"`）。
   - 在未处于依赖锁定期时，优先选择最新版本依赖。
3. **Crate 引入格式**：
   - 子 crate 的 `Cargo.toml` 引入 workspace 依赖时，**统一使用 inline table 语法**：`xxx = { workspace = true }`（不要写成 `xxx.workspace = true`）。
4. **字典序排列**：
   - 根 `Cargo.toml` 的 `[workspace.dependencies]` 与各子 crate 的 `[dependencies]` 均需**按依赖名称字典序排列**。

示例：

```toml
# 根 Cargo.toml
[workspace.dependencies]
mlua = { version = "0.12.3", features = ["luajit", "module"] }
nvim_comment = { path = "crates/comment" }
nvim_core_types = { path = "crates/core" }
serde = { version = "1.0.230", features = ["derive"] }
serde_json = "1.0.157"
toml = "1.2.3"
```

```toml
# crates/bridge/Cargo.toml
[dependencies]
mlua = { workspace = true }
nvim_comment = { workspace = true }
nvim_core_types = { workspace = true }
```

## 3. 构建、测试与平台约定

- **构建脚本**：仅使用 `scripts/build.sh`（macOS / Linux）与 `scripts/build.bat`（Windows），不使用 `Makefile`。
- **开发阶段验证**：当前仅在 macOS 上测试验证。
- **动态库产物**：`lua/nvim_core.so`（Windows 为 `.dll`）为构建产物，已加入 `.gitignore`，禁止提交。
- **提交规范**：严禁将 `*.log`（如 `nvim.log`）及 `target/` 等临时/编译产物提交至 Git。

## 4. 代码规范

- **禁止使用递归**：所有树/图/目录遍历等逻辑统一使用显式栈（`Vec`）或循环实现，避免深层数据导致栈溢出。
- **禁止使用 tuple 作为返回类型**：函数/方法返回值禁止使用非单元 tuple（如 `(i64, i64)`、`Option<(A, B)>`、`LuaResult<(A, B)>`），统一使用具名结构体（如 `CursorPos { row, col }`、`PanePair<T> { left, right }`）或仅返回实际需要的单值，保证调用端语义清晰。
- **禁止使用可能不安全的 `as` 类型转换**：严禁对外部输入（Lua 数值、浮点比例等）或未确认边界的整数直接 `as` 强转，应优先使用 `try_from` / `is_finite()` + `clamp` / 范围校验 / 无符号运算替代；确认安全的 `as` 转换必须在代码上方标注 `// safe: <原因>`（如值域已 clamp、数学上界保证、Neovim 行号/字节偏移等）。
- **禁止使用 `.unwrap()` / `.expect()`**（含单元测试 `#[cfg(test)]`）：统一使用 `anyhow` 传递错误上下文；单元测试可直接返回 `anyhow::Result<()>`（或 `Result<(), String>`）并用 `?` 传播。
  - **静态文案**用直接求值：`.context("error msg")?`
  - **动态文案**用惰性求值：`.with_context(|| format!("failed to open {path}"))?`
  - `Option<T>` 同样直接使用 `.context(...)` / `.with_context(...)`，禁止 `.with_context(|| anyhow!(...))`、`.with_context(|| "static")` 与 `.context(format!(...))`。
  - `bridge` 层统一使用 `nvim::to_lua_err` 将 `anyhow::Error` 转换为保留完整错误链的 `LuaError`。
- **代码格式化**：提交 Rust 代码前执行 `cargo +nightly fmt`（遵循根目录 `rustfmt.toml`）。

## 5. 插件与配置约定

- **Settings 架构**：业务插件通过 `nvim_core_types::settings::PluginSpec` 声明可配置项与默认值；配置文件路径为 `stdpath("data")/nvim_core/settings.toml`，格式为 `[plugins.<plugin_name>]`，仅保存与默认值不同的覆盖项。
- **Plugin ID 单一数据源**：每个带配置的插件 crate 在 `src/lib.rs` 中定义 `pub const PLUGIN_ID: &str = "...";`，供 `plugin_spec()` 与 `impl Plugin { const NAME: &'static str = crate::PLUGIN_ID; }` 复用；插件内部读写自身配置统一使用 `XxxPlugin::settings(lua)`（返回 `nvim_sdk::settings::PluginSettings<'_>`），禁止硬编码 `plugin_id` 字符串。仅 `settings_ui` 等按 `PluginSpec` 动态读写的通用代码直接调用 `settings::get_value` / `settings::set_value`。
- **通用模块禁止耦合业务插件**：`settings_ui`、`crates/ui`、`crates/sdk` 等通用层禁止硬编码具体业务插件 ID 或 key（如 `if plugin_id == "dock"`）；跨插件扩展必须通过 `Plugin` trait hook、`nvim_sdk` 通用注册表（如 `settings::register_options` / `dock::register_items`）在 `crates/bridge` 中统一组装注入。
- **快捷键动作纯 Rust 自注册**：业务插件的可配置快捷键动作优先通过 `Plugin::actions() -> Vec<ActionSpec>` 在 Rust 侧声明（复用 `keys::XXX.key` 与 Rust 函数指针），由 `crates/bridge` 汇总并调用 `nvim_sdk::settings::register_actions`，避免 `Rust -> Lua -> Rust` 转发。`settings.register_action` 仅保留给纯 Lua 自定义动作或覆写。
- **用户命令纯 Rust 自注册**：所有 `:NvimCore*` 用户命令统一通过 `Plugin::commands() -> Vec<CommandSpec>` 在 Rust 侧声明，由 `crates/bridge` 在初始化时统一调用 `api.create_user_command` 注册，禁止在 `lua/` 中重复编写插件命令注册代码。
- **禁止插件直接调用 `lua.globals().get(...)`**：`crates/plugins/*` 与 `crates/ui` 禁止直接通过 `lua.globals().get("vim")`（或 `"os"` / `"package"`）获取 Neovim / Lua 模块；必须统一封装到 `nvim_sdk::nvim::NvimApi` 中缓存复用，并通过 `nvim::api(lua)?` 调用。
- **优先使用 Rust 标准库 / Crate**：除 Neovim 提供的宿主 `vim` API 外，凡能用 Rust 标准库或 crate 解决的能力（如日期时间 `chrono`），禁止调用 Lua 标准库模块（如 `os`）。
- **线程安全**：后续引入后台线程时，禁止在子线程直接调用 Lua 或 Neovim API，需通过 `vim.uv.new_async()` 回到主线程执行。
- **懒加载**：`nvim_core` 顶层导出使用 `__index` 元表对子模块按需初始化。
