# `git` 插件设计文档

零第三方插件，面向日常编辑体验的内置 Git 集成插件。在保留现有轻量状态/分支能力（服务 `tree` 与 `dock`）的基础上，逐步补齐 **signcolumn gutter、hunk 操作、inline blame 与 status / diff / branch 交互浮窗**。

## 1. 现状（M0，已完成）

- 模块位置：`crates/plugins/git/`
- 已具备能力：
  - `git.status(root)`：解析 `git status --porcelain=v1 -z --untracked-files=all`，支持 rename/copy，并按 `Conflict > Modified > Added/Untracked/Deleted` 规则向上冒泡到祖先目录（供 `tree` 使用）。
  - `git.branch(dir)`：迭代查找 `.git/HEAD`（支持 worktree / submodule 的 `gitdir:` 指针），零子进程读取分支名或 detached HEAD 7 位短 SHA（供 `dock` 使用）。
- 尚未具备：配置项、用户命令、快捷键、buffer 级 diff/gutter、hunk 操作、blame 与交互 UI。

## 2. 目标架构

```text
crates/plugins/git/
├── Cargo.toml
└── src/
    ├── lib.rs       # PLUGIN_ID, Plugin trait impl (schema, actions, commands)
    ├── config.rs    # keys, plugin_spec()
    ├── core.rs      # 保留：status 解析、HEAD 读取、仓库根目录发现（零 mlua）
    ├── diff.rs      # unified=0 diff 解析、Hunk 计算、patch 构造（零 mlua）
    ├── blame.rs     # git blame --porcelain 解析与格式化（零 mlua）
    ├── actions.rs   # stage / unstage / reset / checkout 等写操作（仅调用 git CLI）
    └── ui.rs        # gutter extmark、blame 虚文本、hunk preview、status/branch 弹窗
```

### 遵循规范
- **零第三方依赖**：全部通过系统 `git` CLI + `nvim_sdk` + `nvim_ui`（`Popup` / `PaneView` / `Toast` / `Confirm`）实现。
- **禁止递归**：目录向上查找、diff/status 遍历统一使用循环或显式栈。
- **无 tuple 返回、无 `.unwrap()` / `.expect()`**：所有解析结构使用具名结构体，`anyhow` 传递错误上下文。
- **线程安全与性能**：耗时的 `git diff` / `git blame` / `git log` 支持防抖与缓存；若引入后台线程，通过 `mpsc` + 主线程回调更新 `extmark`，子线程零 Lua / Neovim API 调用。
- **不破坏现有契约**：继续导出 `nvim_git::{GitStatus, current_branch, parse_head_content, parse_porcelain_z, repo_status}` 与 Lua `git.status` / `git.branch`。

## 3. 分阶段开发计划

### M1：Signcolumn Git Gutter 与 Hunk 跳转（基础体验）

**目标**：打开 Git 仓库中的文件时，左侧 `signcolumn` 实时标出增/删/改行，并支持在 hunk 间快速跳转。

- **纯 Rust 解析（`diff.rs`）**：
  - 调用 `git -C <root> diff --no-color --no-ext-diff -U0 -- <relpath>` 与 `HEAD` / index 对比（含新文件未跟踪处理）。
  - 解析 `@@ -old_start[,old_len] +new_start[,new_len] @@` 生成 `Vec<Hunk>`（含 `kind`: `Add` / `Change` / `Delete` / `TopDelete` / `ChangeDelete`、起止行号及增删行内容）。
  - 单元测试覆盖纯新增、纯删除、文件头删除、修改、多 hunk 连续等场景。
- **Gutter 渲染（`ui.rs`）**：
  - 使用独立 namespace 的 `extmark`（`sign_text` + `sign_hl_group`）绘制侧边栏标记，默认符号：
    - 新增：`▎`（`GitSignsAdd` / `DiagnosticOk`）
    - 修改：`▎`（`GitSignsChange` / `DiagnosticWarn`）
    - 删除：`▁` 或 `▸`（`GitSignsDelete` / `DiagnosticError`）
  - 监听 `BufEnter`、`BufWritePost`、`TextChanged`、`TextChangedI`（防抖）、`FocusGained`，刷新当前 buffer 的 gutter。
  - 实时内存 diff：未保存时将当前 buffer 内容通过 stdin 传给 `git diff` 或直接对比缓存的 `HEAD` 原文，确保编辑后立即可见。
- **Hunk 跳转**：
  - `]c` / `[c`（支持配置与 `Plugin::actions()` 自注册）：跳到下一/上一 hunk（末尾/顶部支持循环提示）。

**验收标准**：编辑已跟踪文件时无需保存即可看到 gutter 变化；`]c` / `[c` 可在 hunk 间准确跳转；非仓库文件零报错、零性能开销。

### M2：Hunk 预览与局部操作

**目标**：无需离开当前文件即可预览差异、暂存、撤销单个 hunk。

- **Hunk Preview**：
  - 基于 `nvim_ui::components::Popup` 在光标附近弹出当前 hunk 的 diff（绿色新增 / 红色删除 / 标题显示 `+a/-b` 行数）。
  - 再按一次或移动光标 / `q` / `<Esc>` 自动关闭。
- **Hunk Stage / Unstage / Reset（`actions.rs`）**：
  - 根据当前 hunk 构造合法 unified diff patch（含 `diff --git`、`---`/`+++` 与 `@@` 头），通过 `git apply --cached --unidiff-zero` 暂存，或 `git apply --cached -R --unidiff-zero` 取消暂存。
  - `reset_hunk`：将当前 buffer 中对应行范围恢复为 `HEAD`/index 内容（支持 `u` 撤销，不直接破坏磁盘未保存内容）。
  - 全部操作完成后触发当前 buffer gutter 刷新，并通过 `Toast` 提示结果。
- **Visual 选区支持（可选）**：仅对选区覆盖的行生成 partial hunk 并 stage/reset。

**验收标准**：单个文件有多处修改时，可只 stage 其中 1 个 hunk，并用 `git diff --cached` 验证结果精确无误；reset 可被 Neovim `u` 撤销。

### M3：Inline Blame 与 Blame 浮窗

**目标**：快速了解当前行是谁、何时、因为什么提交修改的。

- **纯 Rust 解析（`blame.rs`）**：
  - 执行 `git -C <root> blame --line-porcelain -L <line>,<line> -- <relpath>`。
  - 解析 `BlameInfo { sha, author, time, summary, is_uncommitted }`。
  - 复用 `format_relative_age` 风格的时间格式化（如 `3h ago`、`2d ago`）。
- **展示模式**：
  - **Inline Blame**（默认关闭或可配置延迟）：`CursorHold` 时在当前行行尾渲染低对比度（`Comment`）虚文本，如 `  alice · 2d ago · feat(session): add picker`。
  - **Blame 浮窗**（`:NvimCoreGitBlame`）：展示完整 commit hash、作者、时间与 commit message（支持 `Popup`）。
  - 未提交行显示 `Not Committed Yet`。

**验收标准**：对已提交行、未提交新行、二进制/未跟踪文件均可安全处理，移动光标不产生明显卡顿。

### M4：Status / Branch / Log 交互弹窗（固定尺寸分页）

**目标**：提供统一的键盘驱动 Git 面板，复用 `session` / `ui` 的固定尺寸弹窗视觉风格。

- **`:NvimCoreGitStatus`**：
  - 列出 Staged / Unstaged / Untracked / Conflict 四组文件。
  - 快捷键：`j`/`k` 移动，`<CR>` 打开文件，`s` stage/unstage，`r` restore（`Confirm` 二次确认），`d` 打开 diff 浮窗，`q`/`<Esc>` 关闭。
- **`:NvimCoreGitBranches`**：
  - 固定高度 + 分页弹窗（与 `:NvimCoreSessionList` 视觉一致），标记当前分支。
  - 快捷键：`<CR>` 切换分支（存在未保存修改时警告提示），`c` 基于当前分支新建，`q`/`<Esc>` 关闭。
  - 切换后自动刷新 `dock` 分支名、`tree` 状态与当前打开 buffer 的 gutter。
- **`:NvimCoreGitLog`**：
  - 分页展示最近提交（短 hash、作者、相对时间、标题），`<CR>` 在浮窗中查看该 commit 的 `--stat` 与 diff。

**验收标准**：所有弹窗尺寸统一、键盘操作流畅，与 `tree` / `dock` 状态联动一致。

## 4. Settings Schema（计划，`PLUGIN_ID = "git"`）

| 配置项 | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `enable_gutter` | `bool` | `true` | 是否在 `signcolumn` 显示 git gutter |
| `inline_blame` | `bool` | `false` | 是否启用当前行行尾 blame 虚文本 |
| `blame_delay_ms` | `i64` | `400` | inline blame 触发延迟（毫秒） |
| `next_hunk` | `keymap` | `"]c"` | 跳到下一个 hunk |
| `prev_hunk` | `keymap` | `"[c"` | 跳到上一个 hunk |
| `preview_hunk` | `keymap` | `"<leader>gp"` | 预览当前 hunk diff |
| `stage_hunk` | `keymap` | `"<leader>gs"` | 暂存/取消暂存当前 hunk |
| `reset_hunk` | `keymap` | `"<leader>gr"` | 撤销当前 hunk 修改 |
| `blame_line` | `keymap` | `"<leader>gb"` | 浮窗查看当前行 blame |

## 5. 用户命令（计划，`Plugin::commands()` 自注册）

| 命令 | 阶段 | 说明 |
| --- | --- | --- |
| `:NvimCoreGitToggleGutter` | M1 | 切换 signcolumn gutter 开关 |
| `:NvimCoreGitNextHunk` | M1 | 跳到下一个 hunk |
| `:NvimCoreGitPrevHunk` | M1 | 跳到上一个 hunk |
| `:NvimCoreGitPreviewHunk` | M2 | 浮窗预览当前 hunk diff |
| `:NvimCoreGitStageHunk` | M2 | 暂存当前 hunk |
| `:NvimCoreGitUnstageHunk` | M2 | 取消暂存当前 hunk |
| `:NvimCoreGitResetHunk` | M2 | 撤销当前 hunk |
| `:NvimCoreGitBlame` | M3 | 浮窗查看当前行 blame |
| `:NvimCoreGitStatus` | M4 | 打开 Git 状态弹窗 |
| `:NvimCoreGitBranches` | M4 | 打开分支切换弹窗 |
| `:NvimCoreGitLog` | M4 | 打开提交历史弹窗 |

## 6. 明确不做的事（Non-goals）

- 不内置完整 Git 客户端（如 rebase 交互编排、stash 复杂管理、submodule/LFS 图形界面）；需要重度操作时直接使用现有终端插件（`terminal`）执行 `git` CLI 或 `lazygit`。
- 不引入 `libgit2` 等重型 C 依赖，保持仓库编译快、跨平台零额外构建负担。
