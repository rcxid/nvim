# `crates` 插件设计文档

零第三方插件，面向 Rust Workspace 的 `Cargo.toml` 全量解析、版本升级提示、补全与治理插件。

以 **Workspace 级别解析** 为一等公民（而非孤立的单文件解析），正确处理根 `[workspace.dependencies]` 与子 crate 中 `dep_a = { workspace = true }` 的继承、提示、跳转与升级。

## 1. 总体架构

```text
crates/plugins/crates/
├── Cargo.toml
└── src/
    ├── lib.rs       # Plugin trait impl, commands(), schema()
    ├── config.rs    # PLUGIN_ID, keys, plugin_spec()
    ├── workspace.rs # Workspace root 发现、members 展开（迭代）、Cargo.toml / Cargo.lock 解析
    ├── index.rs     # 本地 Cargo 索引读取 + 磁盘 TTL 缓存 + 后台 Sparse Index 刷新
    ├── completion.rs# version / features / option 键补全逻辑（零 mlua）
    ├── edit.rs      # 保留注释与排版的安全升级/排序写回（toml_edit 或行级替换）
    └── ui.rs        # extmark 行尾提示、vim.fn.complete()、gd 跳转、Hover 浮窗
```

### 遵循规范
- **禁止递归**：`members` glob 展开与目录向上查找均使用循环或显式栈（`Vec`）。
- **线程安全**：网络刷新与索引扫描在后台 `std::thread` 执行，通过 `mpsc::channel` 回传，主线程 `defer_fn` 更新 `extmark` 与缓存；子线程零 Lua / Neovim API 调用。
- **零第三方补全依赖**：直接使用 Neovim 原生 `vim.fn.complete()`（配合 `TextChangedI` / `omnifunc`），不依赖 `nvim-cmp` 或 `blink.cmp`。

## 2. Workspace 全量解析

从当前打开的 `Cargo.toml` 向上查找包含 `[workspace]` 的根目录：

1. 解析根 `workspace.members`（支持 `crates/plugins/*` 等 glob 模式）。
2. 建立根 `[workspace.dependencies]` 单一数据源表（记录声明版本、特性、行号、是否为 `path` / `git` 依赖）。
3. 解析各子 crate 的 `[dependencies]`、`[dev-dependencies]`、`[build-dependencies]`、`[target.'...'.dependencies]`（支持 `package = "..."` 重命名）：
   - 遇到 `dep_a = { workspace = true }` 时回溯到根定义，**不报错、不重复查询**，直接显示继承版本与升级状态（例如 `→ ws 1.0.230 ↑ 1.0.235`）。
   - 子 crate 写了具体版本、但根 `[workspace.dependencies]` 已存在同名依赖时，标记「未统一到 workspace」提示。
4. 解析 `Cargo.lock` 获取每个 crate 的**实际锁定版本**，区分「声明约束」与「生效版本」。

## 3. 数据来源与缓存策略

1. **本地 Cargo 索引缓存优先**（`~/.cargo/registry/index/`）：离线可用、毫秒级读取、无网络抖动。
2. **磁盘 TTL 缓存**（`stdpath("data")/nvim_core/crates_cache/`）：缓存查询结果与过期时间，避免重复请求。
3. **后台按需刷新**：缓存过期或用户显式刷新时，使用同步 HTTP 客户端 `ureq`（无 `tokio`）请求 crates.io Sparse Index（`https://index.crates.io/`），完成后在主线程刷新 `extmark`。

## 4. 核心功能设计

### 4.1 可升级版本提示（`extmark` 行尾虚拟文本）

| 状态 | 展示示例 | 高亮组 |
| --- | --- | --- |
| 已是最新 | `✓ 1.0.230` | `DiagnosticOk` / `Comment` |
| patch / minor 可升 | `↑ 1.0.235` | `DiagnosticWarn` |
| major 破坏性升级 | `↑ 2.0.0 (major)` | `DiagnosticError` |
| Yanked 版本 | `⚠ yanked` | `DiagnosticError` |
| Workspace 继承 | `→ ws 1.0.230 (↑ 1.0.235)` | 随根依赖状态着色 |
| 重复/分裂版本 | `⚠ split: 0.9 / 1.0` | `DiagnosticWarn` |

### 4.2 Insert 模式三级补全（`vim.fn.complete()`）

1. **版本补全**（光标位于 `version = "|"` 内）：
   - 按 semver 倒序展示可用版本。
   - 默认过滤 pre-release（`-alpha` / `-beta` / `-rc`，受 `show_prerelease` 控制），yanked 版本标注警告。
2. **Feature 补全**（光标位于 `features = ["|"]` 内）：
   - 读取对应版本的 `features` 列表，自动过滤已填写项。
   - 支持展示 `default` 及隐含依赖（如 `dep:`）。
3. **Option 键补全**（光标位于 `dep = { | }` 内）：
   - 补全合法键：`version`、`features`、`default-features`、`optional`、`workspace`、`path`、`git`、`branch`、`tag`、`rev`、`package`、`registry`。
   - 自动排除当前行已存在的键，以及互斥键（例如已有 `workspace = true` 时不再提示 `version` / `path` / `git` / `branch` / `tag` / `rev`）。

### 4.3 增强交互与治理

- **回溯跳转（`gd`）与内联版本提示**：
  - 子 crate 的 `dep_a = { workspace = true }` 默认通过行尾 `extmark` 直接展示实际使用的版本（来自根 `[workspace.dependencies]` 与 `Cargo.lock`，如 `→ ws 1.0.230`；若有更新则同时显示 `↑ 1.0.235`），**无需跳转也能直观看到版本**。
  - 按 `gd` 可直接跳转到根 `Cargo.toml` 对应行。
- **Hover 详情浮窗（`K`）**：复用 `Popup` 展示简介、仓库 URL、锁定/最新版本、可用 features、license 与 MSRV（`rust-version`）。
- **一键升级**：单行升级（兼容 / 最新大版本）与整个 Workspace 批量升级；在子 crate 上执行时自动定位并改写根 `Cargo.toml`，写回过程保留注释与排版。
- **字典序排序（`:NvimCoreCratesSort`）**：对齐 `AGENTS.md` 约定，对 `[workspace.dependencies]` 与各子 crate `[dependencies]` 按依赖名排序。

## 5. Settings Schema 与用户命令

### 5.1 Settings（接入 `:NvimCoreSettings`，`PLUGIN_ID = "crates"`）

| key | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `enabled` | `Bool` | `true` | 全局开关 |
| `offline` | `Bool` | `false` | 仅使用本地 Cargo 索引与磁盘缓存，不发起网络请求 |
| `show_prerelease` | `Bool` | `false` | 版本提示与补全是否包含 pre-release |
| `cache_ttl_mins` | `Int` (`5..=10080`) | `120` | 磁盘缓存有效期（分钟） |
| `workspace_hints` | `Bool` | `true` | 在 `workspace = true` 行显示继承版本与升级状态 |

### 5.2 用户命令（通过 `Plugin::commands()` 自注册）

| 命令 | 说明 |
| --- | --- |
| `:NvimCoreCratesRefresh` | 手动刷新当前 Workspace 的索引缓存与提示 |
| `:NvimCoreCratesUpgrade` | 升级光标所在依赖（`workspace = true` 自动改写根文件） |
| `:NvimCoreCratesUpgradeAll` | 批量升级当前 Workspace 内可兼容升级的依赖 |
| `:NvimCoreCratesSort` | 按字典序排序当前 `Cargo.toml` 的依赖表 |

## 6. 里程碑

- **M1（解析 + 提示 + 跳转）✅**：Workspace `Cargo.toml` / `Cargo.lock` 全量解析、本地 Cargo 索引读取、`extmark` 行尾升级提示（含 `workspace = true` 内联版本显示）与 `gd` 跳转根依赖。
- **M2（三级补全）✅**：基于原生 `vim.fn.complete()` 实现 `version` / `features` / `option` 键补全（兼容 NUL 分隔的 `.cache/` 索引）。
- **M3（联网刷新 + 一键升级）✅**：后台线程经 `curl` 拉取 Sparse Index + 磁盘 TTL 缓存 + `ToastHandle` 实时进度条；支持单条/全量升级（保留注释与排版，自动改写根 `Cargo.toml`）；已额外适配 Cargo `[registry] global-min-publish-age` 冷却期（两个独立开关）。
- **M4（详情与诊断）✅**：`K` Hover 详情浮窗、yanked / 多版本分裂 / 未统一 workspace 告警、`:NvimCoreCratesSort`。
