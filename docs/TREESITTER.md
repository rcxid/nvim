# `treesitter` 插件设计文档

零第三方插件（不依赖 `nvim-treesitter`、不依赖 `tree-sitter` CLI / Node.js），复用 Neovim 内置 `vim.treesitter` 高亮引擎，在自研 Rust 插件 `crates/plugins/treesitter` 中封装 parser 与 queries 的本地管理、按语言自动启用与配置界面接入。

## 1. 背景与现状

- 当前环境：**Neovim v0.13.0**（支持 Treesitter ABI 13–15），已具备 `/usr/bin/git` 与 `/usr/bin/cc`。
- Neovim 官方仅内置 8 个 parser：`c`、`diff`、`lua`、`markdown`、`markdown_inline`、`query`、`vim`、`vimdoc`。
- `rust`、`toml`、`json` 等常用开发语言未内置，需要额外安装 `parser/<lang>.so` 与 `queries/<lang>/*.scm`。
- 当前配置未调用 `vim.treesitter.start()`，打开 Rust 文件仍走传统正则 `syntax` 高亮。

> 注意：Neovim 0.13 中 `vim.treesitter.language.add(lang)` 会惰性返回 `true`，检测 parser 是否真实可用需使用 `vim.treesitter.language.inspect(lang)` 或检查 `parser/<lang>.so`。

## 2. 总体架构

```text
crates/plugins/treesitter/
├── Cargo.toml
└── src/
    ├── lib.rs       # Plugin trait impl, commands(), schema(), setup()
    ├── config.rs    # PLUGIN_ID, keys, plugin_spec()
    ├── registry.rs  # 内置官方语言清单（repo / src_dir / queries_dir / scanner）
    ├── installer.rs # git clone --depth 1 + cc 编译 .so + 拷贝 queries/*.scm
    └── ui.rs        # FileType 自动启用、状态查看、命令实现
```

- **渲染引擎**：直接复用 Neovim 内置 `vim.treesitter.start(bufnr, lang)`，零重复造轮子，并可与 `rust-analyzer` 等 LSP 的 semantic tokens 叠加生效。
- **本地存储路径**（不污染 Git 仓库）：

```text
stdpath("data")/nvim_core/
├── parser/
│   ├── rust.so
│   ├── toml.so
│   └── json.so
└── queries/
    ├── rust/
    │   ├── highlights.scm
    │   ├── injections.scm
    │   └── locals.scm
    ├── toml/
    │   └── highlights.scm
    └── json/
        └── highlights.scm
```

- **`runtimepath` 注入**：`treesitter.setup()` 时将 `stdpath("data")/nvim_core` prepend 至 `vim.opt.runtimepath`（若尚未加入）。

## 3. 零 CLI 编译机制

主流官方 `tree-sitter-*` 仓库均已提交预生成的 `src/parser.c`（以及可选的 `src/scanner.c`）与 `queries/*.scm`，因此无需安装 `tree-sitter` CLI 或 Node.js。

安装流程（单语言）：

1. 在临时目录执行 `git clone --depth 1 <repo> <tmp_dir>`（仅拉取最新 commit，减少体积）。
2. 检查 `<tmp_dir>/<src_dir>/parser.c` 是否存在；若存在 `scanner.c` / `scanner.cc` 一并加入编译输入。
3. 使用系统 C 编译器编译动态库：
   - **macOS**：
     ```sh
     cc -O2 -shared -fPIC -undefined dynamic_lookup -I <src_dir> <parser.c> [scanner.c] -o <data_dir>/parser/<lang>.so
     ```
   - **Linux**：
     ```sh
     cc -O2 -shared -fPIC -I <src_dir> <parser.c> [scanner.c] -o <data_dir>/parser/<lang>.so
     ```
   - （后续 Windows 按需补充 `cl` / `zig cc` 分支。）
4. 将 `<tmp_dir>/<queries_dir>/*.scm` 拷贝至 `<data_dir>/queries/<lang>/`。
5. 清理临时目录，并在主线程刷新高亮（对匹配的已打开 buffer 调用 `vim.treesitter.start()`）。

### 线程安全约定

- 编译与网络拉取属于耗时操作，禁止阻塞主线程。
- 严格遵守 `AGENTS.md` 规定：**禁止在子线程调用 Lua 或 Neovim API**；后续接入后台线程时通过 `vim.uv.new_async()` 回到主线程执行通知与 `vim.treesitter.start()`。

## 4. 内置语言清单（首期）

| 语言 | 仓库 | 备注 |
| --- | --- | --- |
| `rust` | `https://github.com/tree-sitter/tree-sitter-rust` | 含 `scanner.c` |
| `toml` | `https://github.com/tree-sitter-grammars/tree-sitter-toml` | 含 `scanner.c` |
| `json` | `https://github.com/tree-sitter/tree-sitter-json` | 仅 `parser.c` |
| `bash` | `https://github.com/tree-sitter/tree-sitter-bash` | 含 `scanner.c` |
| `yaml` | `https://github.com/tree-sitter-grammars/tree-sitter-yaml` | 含 `scanner.c` |
| `python` | `https://github.com/tree-sitter/tree-sitter-python` | 含 `scanner.c` |
| `go` | `https://github.com/tree-sitter/tree-sitter-go` | 仅 `parser.c` |
| `javascript` | `https://github.com/tree-sitter/tree-sitter-javascript` | 含 `scanner.c` |
| `typescript` | `https://github.com/tree-sitter/tree-sitter-typescript` | `typescript/src` 子目录，含 `scanner.c` |

> 清单保持精简并集中于 `registry.rs`，后续按需扩充。

## 5. Settings Schema 与用户命令

### 5.1 Settings（接入 `:NvimCoreSettings`）

`PLUGIN_ID = "treesitter"`：

| key | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `enabled` | `Bool` | `true` | 全局开关 |
| `languages` | `StringList` | `[]` | 允许自动启用的语言列表；空列表表示对所有已安装 parser 自动启用（可用 `ListEditor` 编辑） |
| `fold` | `Bool` | `false` | 可选开启 `foldmethod=expr` + `vim.treesitter.foldexpr()` |

### 5.2 用户命令（通过 `Plugin::commands()` 纯 Rust 自注册）

| 命令 | 说明 |
| --- | --- |
| `:NvimCoreTreesitterInstall [lang]` | 安装指定语言（无参数时弹出选择菜单或安装默认缺失列表） |
| `:NvimCoreTreesitterStatus` | 查看内置语言清单与当前 buffer 的 parser 安装/启用状态 |
| `:NvimCoreTreesitterToggle` | 切换当前 buffer 的 Tree-sitter 高亮（`start` / `stop`） |

## 6. `NvimApi` 扩展（`crates/sdk/src/nvim.rs`）

按项目规则，禁止插件直接 `lua.globals().get("vim")`，需在 `NvimApi` 中统一缓存：

- `treesitter_start(buf, lang)` -> `vim.treesitter.start`
- `treesitter_stop(buf)` -> `vim.treesitter.stop`
- `treesitter_lang_inspect(lang)` -> `vim.treesitter.language.inspect`（用于真实检测 parser 是否已安装）
- `treesitter_get_lang(ft)` -> `vim.treesitter.language.get_lang`
- `rtp_prepend(path)` -> 将 `stdpath("data")/nvim_core` 加入 `runtimepath`

## 7. 里程碑

- **M1（核心启用 + 状态）✅**：扩展 `NvimApi`，新增 `crates/plugins/treesitter`，注册 `schema()` / `commands()`，`setup()` 时 prepend `runtimepath` 并监听 `FileType` 自动调用 `vim.treesitter.start()`，实现 `:NvimCoreTreesitterStatus` 与 `:NvimCoreTreesitterToggle`。
- **M2（本地安装器）✅**：实现 `registry.rs` 与 `installer.rs`（`git clone --depth 1` + `cc` 编译 `.so` + 拷贝 `queries/*.scm`），实现 `:NvimCoreTreesitterInstall [lang]` 并验证 `rust`。
- **M3（体验打磨）✅**：后台线程异步安装（`std::thread` + `mpsc::channel` + 主线程 `defer_fn` 轮询，不阻塞编辑器，防重复并发，完成时 `Toast` 通知并自动刷新匹配 buffer）；无参数 `:NvimCoreTreesitterInstall` 弹出 `Menu::select` 浮窗直接从支持列表中选择（无需手动输入）；配套 Zed One Dark 配色主题 [colors/nvim_core.lua](../colors/nvim_core.lua)。
