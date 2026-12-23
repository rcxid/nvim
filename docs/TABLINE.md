# `tabline` 插件说明

> 目标：零第三方依赖的原生 Rust 顶部 buffer 标签栏，支持文件名严格居中、hover 时显示关闭按钮且文字零位移、未保存圆点提示、与左侧 `tree` 栏标题对齐以及可选分隔符配置。

---

## 1. Crate 结构

```text
crates/plugins/tabline/
├── Cargo.toml
└── src/
    ├── lib.rs     # TablinePlugin + impl Plugin（NAME / schema / build）
    ├── config.rs  # PLUGIN_ID + keys + plugin_spec()
    ├── core.rs    # 纯 Rust：TabItem、居中对称排版、TabRange 命中区间、转义 + 单元测试（零 mlua）
    └── ui.rs      # Neovim 交互：采集 buffer、tree 偏移、<MouseMove> hover、click/close、setup
```

入口已由 [init.lua](../init.lua) 直接调用 `require("nvim_core").tabline.setup()`（已移除 `lua/config/tabline.lua`）。

---

## 2. 配置项（`PluginSpec`，接入 `:NvimCoreSettings`）

| `key` | 类型 | 默认值 | 说明 |
|---|---|---|---|
| `show_close_on_hover` | `Bool` | `true` | 鼠标悬停在 tab 上时右侧显示关闭按钮 `×` |
| `pad_width` | `Int` (`1..=8`) | `3` | 文件名两侧对称留白列数（至少 3 列以完整容纳 ` × ` / ` ● `） |
| `separator` | `String` | `""` | 相邻 tab 间可选分隔符（如 `│`），留空不显示 |
| `show_modified_dot` | `Bool` | `true` | 未保存 buffer 在非 hover 状态下于右侧显示 `●` |

---

## 3. 实现要点

- **居中零位移**：每个 tab 两侧固定预留 `pad_width` 列，右侧槽位在 `"   "` / `" ● "` / `" × "` 间切换，总列宽恒定，hover 显示或隐藏关闭按钮时文件名不会移动。
- **真实显示宽度**：通过 `NvimApi::strdisplaywidth` / `strcharpart` 计算终端列宽，保证中文与图标场景下 hover 命中区间 `TabRange` 精确。
- **轻量 `<MouseMove>`**：使用 `NvimApi::getmousepos` 与缓存的 `TabState.ranges` 匹配；仅当 `hovered_buf` 发生变化时才 `schedule` 触发 `redrawtabline`。
- **零插件耦合（`PanelSlot`）**：通过 `nvim_sdk::panel::slot_width(Left)` / `slot_title(Left)` 读取左侧面板宽度与标题，并通过 `panel::is_center_win` / `panel::find_center_win` 定位主编辑区，不直接依赖 `nvim_tree` crate。
- **分隔符背景融合**：定义 `NvimCoreTabLineSep` 高亮组（继承 `TabLine.bg` + `Comment.fg`），并监听 `ColorScheme` 自动刷新。
- **点击回调兼容**：`click` 与 `close` 使用 `(buf: i64, _rest: LuaVariadic<LuaValue>)` 签名，兼容 Neovim 传参格式。
