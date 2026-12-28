# `agent` 插件设计文档

零第三方插件，基于 `nvim_core` 现有基础设施（`PanelSlot`、`nvim_ui`、`Toast`、`Confirm`、后台 `std::thread` + `mpsc` + 主线程 `defer_fn` 轮询）构建的 Neovim Code Agent 插件。

通过 **`Backend` 抽象**同时支持两条路径：
- **`CliBackend`**：桥接官方 CLI（如 Codex CLI / Gemini CLI），复用用户已有的订阅登录，不接触 Token/Cookie。
- **`HttpBackend`**：直连 OpenAI 兼容接口（`/v1/chat/completions` SSE + `tool_calls`），覆盖 API Key、免费层、网关与本地 Ollama。

## 1. 总体架构

```text
agent UI (PanelSlot::Right / Diff / Confirm / Toast / Settings / Dock)
         │
         ▼
   Backend 抽象（流式事件通道 mpsc::Receiver<AgentEvent>）
         ├── CliBackend   ──► 子进程 stdio / ACP（官方 codex / gemini CLI）
         └── HttpBackend  ──► 同步 HTTP SSE（ureq，无 tokio）
```

### 目录结构规划

```text
crates/plugins/agent/
├── Cargo.toml
└── src/
    ├── lib.rs         # Plugin trait impl, commands(), schema(), dock_items()
    ├── config.rs      # PLUGIN_ID, keys, plugin_spec()
    ├── protocol.rs    # AgentEvent / Message / ToolCall 纯数据契约（零 mlua）
    ├── backend/
    │   ├── mod.rs     # Backend trait 与分派
    │   ├── cli.rs     # 官方 CLI 子进程桥接（stdio / ACP）
    │   └── http.rs    # OpenAI 兼容 SSE 客户端（ureq + rustls）
    ├── context.rs     # 选区 / 当前文件采集与敏感文件过滤
    ├── tools.rs       # 最小本地工具集（只读自动 / 写与命令确认）
    └── ui.rs          # 右侧聊天面板、Diff 审查、流式刷新与取消
```

### 线程安全约定

严格遵守 `AGENTS.md`：
- **禁止在子线程调用 Lua 或 Neovim API**。
- HTTP 请求、CLI 子进程读写、工具 I/O 全部在后台 `std::thread` 中执行，通过 `mpsc::channel` 发送 `AgentEvent`。
- 主线程通过 `defer_fn` 周期性轮询 `try_recv()`，增量更新 buffer 与状态提示。

## 2. 双后端设计

### 2.1 `CliBackend`（优先兼容订阅）

- 直接以子进程方式启动用户本机已安装并登录的官方 CLI（例如 `codex` / `gemini`），通过 stdin/stdout（或 ACP JSON-RPC）通信。
- **合规边界**：认证、令牌存储、请求发送完全由官方 CLI 自行管理；插件**不读取、不提取、不转发**任何 OAuth Token 或 Cookie，也不做非官方中转代理。
- **后续增强（preset 适配）**：当前 M1 为纯文本流式模式（每轮独立调用、不绑定特定 CLI）；后续如需支持多轮会话记忆（`session resume`）或结构化显示 tool call，可在 `CliBackend` 中增加针对 `gemini` / `codex` 的轻量 preset 适配层。

### 2.2 `HttpBackend`（自研完整 Agent Loop）

- 对接 OpenAI 兼容协议 `/v1/chat/completions`（SSE 流式输出 + `tool_calls`）。
- 依赖保持轻量：使用 `ureq`（同步 HTTP + rustls）跑在 `std::thread` 中，**不引入 `tokio`**，复用仓库已有的 `serde` / `serde_json`。
- 兼容范围：OpenAI API、Gemini API（OpenAI 兼容端点）、DeepSeek、Qwen、各类网关、本地 Ollama。

## 3. 安全与权限边界

1. **凭证隔离**：`settings.toml` **仅保存环境变量名**（如 `api_key_env = "OPENAI_API_KEY"`），运行时通过 `std::env::var` 读取，严禁明文落盘或提交 Git。
2. **敏感上下文过滤**：自动采集上下文前跳过常见敏感文件（`.env`、`.env.*`、`*.pem`、`*.key`、`id_rsa*`、凭证目录等）。
3. **工具权限分级**：
   - **只读工具**（`read_file`、`list_dir`、`search`）：可配置是否自动执行（`auto_approve_read`）。
   - **写入工具**（`edit_file`、`write_file`）：默认先展示 **Diff 预览** 并经 `Confirm` 确认后再落盘/写回 buffer。
   - **命令工具**（`run_command`）：默认强制人工确认，防止误操作或 prompt injection。
4. **有界循环与随时取消**：Agent 工具调用设置 `max_steps` 上限；支持通过快捷键/命令随时中止当前请求或杀掉子进程。

## 4. UI 与上下文交互

- **侧栏布局**：挂载到 `PanelSlot::Right`（复用 `crates/sdk/src/panel.rs`），包含对话消息区（Markdown 显示）与底部输入区。
- **上下文注入**：
  - 支持将当前 buffer、Visual 选区（附带文件路径、行号范围与 filetype）作为上下文附带发送。
  - 避免盲目塞入整仓代码，保持上下文精简。
- **代码应用**：
  - 对话回复中的代码块支持 Insert / Replace 到当前编辑区选区。
  - 文件级修改优先走 Diff 预览（或原生 `diffsplit`），先审后写。
- **状态集成**：通过 `Plugin::dock_items()` 在 `dock` 中显示精简状态（如 `AI: idle` / `AI: thinking`）。

## 5. Settings Schema 与用户命令

### 5.1 Settings（接入 `:NvimCoreSettings`，`PLUGIN_ID = "agent"`）

| key | 类型 | 默认值 | 说明 |
| --- | --- | --- | --- |
| `backend` | `Enum` | `"cli"` | 后端类型：`cli` / `http` |
| `cli_cmd` | `String` | `"codex"` | `CliBackend` 启动命令（如 `codex` / `gemini`） |
| `base_url` | `String` | `""` | `HttpBackend` OpenAI 兼容接口地址 |
| `model` | `String` | `""` | `HttpBackend` 模型名称 |
| `api_key_env` | `String` | `"OPENAI_API_KEY"` | 保存 API Key 的环境变量名（不存明文） |
| `max_steps` | `Int` (`1..=20`) | `8` | 单轮 Agent 最大工具调用步数 |
| `auto_approve_read` | `Bool` | `true` | 是否自动执行只读工具 |

### 5.2 用户命令（通过 `Plugin::commands()` 自注册）

| 命令 | 说明 |
| --- | --- |
| `:NvimCoreAgentToggle` | 打开/关闭右侧 Agent 面板 |
| `:NvimCoreAgentAsk [prompt]` | 发送指令（存在 Visual 选区时自动附带选区上下文） |
| `:NvimCoreAgentStop` | 中止当前正在进行的流式请求或 CLI 任务 |
| `:NvimCoreAgentClear` | 清空当前对话历史 |

## 6. 里程碑

- **M1（骨架 + 对话 MVP）✅**：搭建 `crates/plugins/agent/`、`PanelSlot::Right` 侧边栏、`AgentEvent` 通道与主线程轮询；已打通 `CliBackend` 通用子进程对话与选区上下文注入。
- **M2（Inline Edit & Diff）**：支持代码块 Insert / Replace 与 Diff 审查确认（先审后写）；完善 `:NvimCoreAgentStop` 取消流程。
- **M3（`HttpBackend` + Tool Loop）**：接入 `ureq` OpenAI 兼容 SSE 流式客户端，实现最小工具集（`read_file` / `list_dir` / `search` / `edit_file` / `run_command`）与权限分级确认。
- **M4（持久化与体验打磨）**：会话历史持久化至 `stdpath("data")/nvim_core/agent/`、敏感文件过滤完善、`dock` 状态指示集成。

## 7. 参考项目与协议

- **Neovim 生态**：`avante.nvim`（侧边栏 + diff 审查）、`codecompanion.nvim`（上下文斜杠命令与 adapter 抽象）。
- **Agent 设计**：`Aider`（diff 应用与上下文控制）、`OpenCode` / `Claude Code`（tool loop 与权限分级）、`Zed Agent`（侧栏交互）。
- **协议**：OpenAI Chat Completions / Responses API、**ACP（Agent Client Protocol）**、**MCP（Model Context Protocol）**。
