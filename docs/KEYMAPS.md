# 快捷键规范与接入清单（`KEYMAPS.md`）

## 1. 命名规则

- 业务插件与功能快捷键统一遵循：**`<leader> + 插件前缀 + 行为键`**（例如 `<leader>gp`、`<leader>ff`、`<leader>pl`）。
- 所有插件快捷键通过 `config.rs`（`SettingKind::Keymap`）+ `Plugin::actions()` 纯 Rust 自注册，自动接入 `:NvimCoreSettings` 与 `which_key`。
- 合理例外（不走 `<leader>`）：
  - 跨模式全局键：`comment`（`<C-/>`）、`terminal`（`<C-\>`）
  - Vim 约定导航键：`git`（`]c` / `[c`）、`lsp`（`gd` / `gD`）

## 2. 接入进度清单

### 已有规范前缀
- [x] **`e` — `tree`**：`<leader>et` Toggle tree
- [x] **`f` — `finder`**：`<leader>ff` Find files / `<leader>fg` Live grep
- [x] **`g` — `git`（M1–M3）**：`<leader>gp` Preview hunk / `<leader>gs` Stage hunk / `<leader>gr` Reset hunk / `<leader>gb` Blame line
- [x] **`l` — `lsp`**：`<leader>lf` Format / `<leader>ld` Diagnostics
- [x] **`s` — `scratch`**：`<leader>sn` New scratch / `<leader>sl` List scratch
- [x] **`t` — `terminal`（基础）**：`<leader>tf` Toggle float / `<leader>tb` Toggle bottom

### 新增规范前缀
- [x] **`p` — `session`**：`<leader>pl` List / `<leader>ps` Save / `<leader>pr` Restore / `<leader>pd` Delete
- [x] **`g` — `git`（M4 弹窗）**：`<leader>gS` Status / `<leader>gB` Branches / `<leader>gL` Log
- [x] **`a` — `agent`**：`<leader>at` Toggle / `<leader>aa` Ask / `<leader>ap` Preset / `<leader>ac` Clear / `<leader>as` Stop
- [x] **`c` — `color`**：`<leader>ct` Toggle / `<leader>cm` Mode / `<leader>cc` Convert
- [x] **`i` — `im`**：`<leader>it` Toggle / `<leader>is` Switch default / `<leader>ic` Current
- [x] **`r` — `crates`**：`<leader>rr` Refresh / `<leader>ru` Upgrade / `<leader>ra` UpgradeAll / `<leader>rs` Sort
- [x] **`r` — `rust`**：`<leader>rm` Expand macro / `<leader>ro` Open Cargo.toml / `<leader>rp` Parent module / `<leader>rw` Reload workspace / `<leader>rt` Runnables
- [x] **`t` — `terminal`（补充）**：`<leader>tl` List / `<leader>tn` New / `<leader>tp` Prev / `<leader>tc` Close
- [x] **`u` — UI / 开关汇总**：`<leader>us` Settings / `<leader>ut` Theme / `<leader>ui` IndentLine / `<leader>ua` Autopairs / `<leader>uj` AccelJK
- [x] **`z` — `treesitter`**：`<leader>zt` Toggle / `<leader>zs` Status / `<leader>zi` Install
