--- 强类型主题定义与渲染 API（零第三方依赖，提供完整 LuaLS 类型注释与补全）。
---
--- 使用示例：
--- ```lua
--- local theme = require("config.theme")
--- theme.apply({
---   name = "my_theme",
---   background = "dark",
---   palette = {
---     bg = "#1e2229",
---     bg_alt = "#1e1d28",
---     bg_float = "#232629",
---     bg_line = "#2e3439",
---     bg_sel = "#186c60",
---     bg_search = "#1abc9c",
---     border = "#414244",
---     fg = "#fcfcfc",
---     fg_dim = "#adb4be",
---     fg_muted = "#9b9ea4",
---     comment = "#9b9ea4",
---     red = "#ed2b2a",
---     green = "#98d8aa",
---     yellow = "#f7d060",
---     blue = "#6acafc",
---     purple = "#a56cc1",
---     cyan = "#1abc9c",
---     orange = "#ffdd88",
---     accent = "#1abc9c",
---   },
---   overrides = {
---     Comment = { italic = false },
---   },
--- })
--- ```

---@alias NvimCoreHexColor string 十六进制颜色值，如 `"#1e2229"`

---@alias NvimCoreBackground
---| '"dark"'
---| '"light"'

---@class NvimCoreHighlight
---@field fg? NvimCoreHexColor 前景色
---@field bg? NvimCoreHexColor 背景色
---@field sp? NvimCoreHexColor 下划线/波浪线颜色
---@field link? string 链接到另一个高亮组名（设置后忽略其它样式字段）
---@field bold? boolean 是否加粗
---@field italic? boolean 是否斜体
---@field underline? boolean 是否下划线
---@field undercurl? boolean 是否波浪下划线
---@field reverse? boolean 是否反转前景/背景
---@field nocombine? boolean 是否禁止与下层高亮合并

---@class NvimCorePalette
---@field bg NvimCoreHexColor 主编辑区背景
---@field bg_alt NvimCoreHexColor 状态栏 / 标签栏等次级背景
---@field bg_float NvimCoreHexColor 浮窗 / 补全菜单背景
---@field bg_line NvimCoreHexColor 当前光标行背景（CursorLine）
---@field bg_sel NvimCoreHexColor 可视模式选区背景（Visual）
---@field bg_search NvimCoreHexColor 搜索 / 匹配括号背景
---@field border NvimCoreHexColor 浮窗边框与窗口分隔线颜色
---@field fg NvimCoreHexColor 主前景色
---@field fg_dim NvimCoreHexColor 次要前景色（非激活窗口 / 标点）
---@field fg_muted NvimCoreHexColor 弱化前景色（行号 / 未激活 tab）
---@field comment NvimCoreHexColor 注释颜色
---@field red NvimCoreHexColor 错误 / 删除 / 警告高危色
---@field green NvimCoreHexColor 成功 / 新增 / 正常色
---@field yellow NvimCoreHexColor 警告 / 修改色
---@field blue NvimCoreHexColor 信息 / 标题 / 链接色
---@field purple NvimCoreHexColor 关键字 / 强调色
---@field cyan NvimCoreHexColor 提示 / 特殊符号色
---@field orange NvimCoreHexColor 常量 / 数字 / 强调搜索色
---@field accent? NvimCoreHexColor 主题主强调色（标题、光标行号、选中菜单等，默认取 `blue`）
---@field diff_add_bg? NvimCoreHexColor DiffAdd 背景（默认 `"#21382c"`）
---@field diff_change_bg? NvimCoreHexColor DiffChange 背景（默认 `bg_line`）
---@field diff_delete_bg? NvimCoreHexColor DiffDelete 背景（默认无）
---@field diff_text_bg? NvimCoreHexColor DiffText 背景（默认 `bg_sel`）
---@field indent_line? NvimCoreHexColor 缩进参考线颜色（默认 `border`）
---@field keyword? NvimCoreHexColor 语法：关键字（默认 `purple`）
---@field string? NvimCoreHexColor 语法：字符串（默认 `green`）
---@field constant? NvimCoreHexColor 语法：常量/数字/布尔（默认 `orange`）
---@field identifier? NvimCoreHexColor 语法：标识符（默认 `fg`）
---@field func? NvimCoreHexColor 语法：函数定义（默认 `blue`）
---@field func_call? NvimCoreHexColor 语法：函数调用（默认 `func`）
---@field func_builtin? NvimCoreHexColor 语法：内置函数（默认 `cyan`）
---@field type_name? NvimCoreHexColor 语法：类型名（默认 `yellow`）
---@field special? NvimCoreHexColor 语法：特殊字符/构造器（默认 `cyan`）
---@field delimiter? NvimCoreHexColor 语法：分隔符（默认 `fg_dim`）
---@field bracket? NvimCoreHexColor 语法：括号（默认 `delimiter`）
---@field attribute? NvimCoreHexColor 语法：属性/注解（默认 `cyan`）
---@field operator? NvimCoreHexColor 语法：运算符（默认 `cyan`）
---@field variable? NvimCoreHexColor 语法：普通变量（默认 `fg`）
---@field var_builtin? NvimCoreHexColor 语法：内置变量如 `self`（默认 `red`）
---@field member? NvimCoreHexColor 语法：结构体字段/成员（默认 `variable`）
---@field module? NvimCoreHexColor 语法：模块/命名空间（默认 `fg_dim`）
---@field label? NvimCoreHexColor 语法：标签（默认 `red`）
---@field preproc? NvimCoreHexColor 语法：预处理/宏/导入（默认 `keyword`）
---@field macro? NvimCoreHexColor 语法：宏调用（默认 `cyan`）
---@field tag? NvimCoreHexColor 语法：HTML/XML 标签（默认 `red`）
---@field tag_attr? NvimCoreHexColor 语法：标签属性（默认 `orange`）
---@field url? NvimCoreHexColor 语法：链接/URL（默认 `cyan`）
---@field lifetime? NvimCoreHexColor 语法：Rust 生命周期（默认 `orange`）
---@field float_border? NvimCoreHexColor 浮窗边框色（默认 `border`）
---@field statusline_fg? NvimCoreHexColor 状态栏前景（默认 `fg_dim`）
---@field statusline_bg? NvimCoreHexColor 状态栏背景（默认 `bg_alt`）
---@field tabline_bg? NvimCoreHexColor 标签栏背景（默认 `bg_alt`）
---@field search_fg? NvimCoreHexColor 搜索匹配前景（默认 `bg`）
---@field terminal? NvimCoreHexColor[] 16 个终端 ANSI 色（索引 1..16 对应 `terminal_color_0..15`）

---@class NvimCoreThemeSpec
---@field name string 主题名称（写入 `vim.g.colors_name`）
---@field background? NvimCoreBackground 明暗模式，默认 `"dark"`
---@field palette NvimCorePalette 语义化调色板
---@field italic_comments? boolean 注释是否斜体，默认 `true`
---@field bold_keywords? boolean 关键字是否加粗，默认 `false`
---@field overrides? table<string, NvimCoreHighlight> 覆盖任意指定高亮组

local M = {}

local REQUIRED_KEYS = {
  "bg",
  "bg_alt",
  "bg_float",
  "bg_line",
  "bg_sel",
  "bg_search",
  "border",
  "fg",
  "fg_dim",
  "fg_muted",
  "comment",
  "red",
  "green",
  "yellow",
  "blue",
  "purple",
  "cyan",
  "orange",
}

---@param palette NvimCorePalette
local function validate_palette(palette)
  assert(type(palette) == "table", "theme.palette must be a table")
  for _, key in ipairs(REQUIRED_KEYS) do
    local val = palette[key]
    assert(
      type(val) == "string" and val:match("^#%x%x%x%x%x%x$"),
      string.format("theme.palette.%s must be a #RRGGBB hex string, got: %s", key, tostring(val))
    )
  end
end

---@param p NvimCorePalette
---@return table<string, any>
local function resolve_palette(p)
  local accent = p.accent or p.blue
  local keyword = p.keyword or p.purple
  local func = p.func or p.blue
  local delimiter = p.delimiter or p.fg_dim
  local variable = p.variable or p.fg

  return {
    bg = p.bg,
    bg_alt = p.bg_alt,
    bg_float = p.bg_float,
    bg_line = p.bg_line,
    bg_sel = p.bg_sel,
    bg_search = p.bg_search,
    border = p.border,
    float_border = p.float_border or p.border,
    statusline_fg = p.statusline_fg or p.fg_dim,
    statusline_bg = p.statusline_bg or p.bg_alt,
    tabline_bg = p.tabline_bg or p.bg_alt,
    search_fg = p.search_fg or p.bg,

    fg = p.fg,
    fg_dim = p.fg_dim,
    fg_muted = p.fg_muted,
    comment = p.comment,

    red = p.red,
    green = p.green,
    yellow = p.yellow,
    blue = p.blue,
    purple = p.purple,
    cyan = p.cyan,
    orange = p.orange,
    accent = accent,

    diff_add_bg = p.diff_add_bg or "#21382c",
    diff_change_bg = p.diff_change_bg or p.bg_line,
    diff_delete_bg = p.diff_delete_bg,
    diff_text_bg = p.diff_text_bg or p.bg_sel,
    indent_line = p.indent_line or p.border,

    keyword = keyword,
    string = p.string or p.green,
    constant = p.constant or p.orange,
    identifier = p.identifier or p.fg,
    func = func,
    func_call = p.func_call or func,
    func_builtin = p.func_builtin or p.cyan,
    type_name = p.type_name or p.yellow,
    special = p.special or p.cyan,
    delimiter = delimiter,
    bracket = p.bracket or delimiter,
    attribute = p.attribute or p.cyan,
    operator = p.operator or p.cyan,
    variable = variable,
    var_builtin = p.var_builtin or p.red,
    member = p.member or variable,
    module = p.module or p.fg_dim,
    label = p.label or p.red,
    preproc = p.preproc or keyword,
    macro = p.macro or p.cyan,
    tag = p.tag or p.red,
    tag_attr = p.tag_attr or p.orange,
    url = p.url or p.cyan,
    lifetime = p.lifetime or p.orange,

    terminal = p.terminal or {
      p.bg,
      p.red,
      p.green,
      p.yellow,
      p.blue,
      p.purple,
      p.cyan,
      p.fg,
      p.fg_muted,
      p.red,
      p.green,
      p.yellow,
      p.blue,
      p.purple,
      p.cyan,
      p.fg,
    },
  }
end

---@param group string 高亮组名
---@param opts NvimCoreHighlight 高亮样式
local function set(group, opts)
  vim.api.nvim_set_hl(0, group, opts)
end

--- 应用一套强类型主题定义到当前 Neovim 会话。
---@param spec NvimCoreThemeSpec 主题定义
function M.apply(spec)
  assert(type(spec) == "table", "theme spec must be a table")
  assert(type(spec.name) == "string" and spec.name ~= "", "theme.name must be a non-empty string")
  validate_palette(spec.palette)

  local c = resolve_palette(spec.palette)
  local italic_comments = spec.italic_comments ~= false
  local bold_keywords = spec.bold_keywords == true

  vim.cmd("highlight clear")
  if vim.fn.exists("syntax_on") == 1 then
    vim.cmd("syntax reset")
  end

  vim.g.colors_name = spec.name
  vim.o.termguicolors = true
  vim.o.background = spec.background or "dark"

  for i = 0, 15 do
    if c.terminal[i + 1] then
      vim.g["terminal_color_" .. i] = c.terminal[i + 1]
    end
  end

  -- Core editor UI
  set("Normal", { fg = c.fg, bg = c.bg })
  set("NormalNC", { fg = c.fg_dim, bg = c.bg })
  set("NormalFloat", { fg = c.fg, bg = c.bg_float })
  set("FloatBorder", { fg = c.float_border, bg = c.bg_float })
  set("FloatTitle", { fg = c.accent, bg = c.bg_float, bold = true })
  set("FloatFooter", { fg = c.accent, bg = c.bg_float })
  set("EndOfBuffer", { fg = c.bg, bg = c.bg })
  set("Cursor", { reverse = true })
  set("lCursor", { link = "Cursor" })
  set("CursorIM", { link = "Cursor" })
  set("TermCursor", { link = "Cursor" })
  set("CursorLine", { bg = c.bg_line })
  set("CursorColumn", { link = "CursorLine" })
  set("ColorColumn", { bg = c.bg_line })
  set("LineNr", { fg = c.fg_muted })
  set("LineNrAbove", { link = "LineNr" })
  set("LineNrBelow", { link = "LineNr" })
  set("CursorLineNr", { fg = c.accent, bold = true })
  set("CursorLineFold", { fg = c.fg })
  set("CursorLineSign", { link = "CursorLineNr" })
  set("SignColumn", { fg = c.fg_muted, bg = c.bg })
  set("FoldColumn", { fg = c.fg_muted, bg = c.bg })
  set("Folded", { fg = c.fg_muted })
  set("WinSeparator", { fg = c.border, bg = c.bg })
  set("Visual", { bg = c.bg_sel })
  set("VisualNOS", { link = "Visual" })
  set("Search", { fg = c.search_fg, bg = c.bg_search })
  set("IncSearch", { fg = c.search_fg, bg = c.orange, bold = true })
  set("CurSearch", { fg = c.search_fg, bg = c.orange, bold = true })
  set("Substitute", { link = "Title" })
  set("MatchParen", { fg = c.accent, bg = c.bg_search, bold = true })
  set("Pmenu", { fg = c.fg, bg = c.bg_float })
  set("PmenuSel", { fg = c.bg, bg = c.accent, bold = true })
  set("PmenuKind", { link = "Pmenu" })
  set("PmenuKindSel", { link = "PmenuSel" })
  set("PmenuExtra", { link = "Pmenu" })
  set("PmenuExtraSel", { link = "PmenuSel" })
  set("PmenuSbar", { bg = c.bg_alt })
  set("PmenuThumb", { bg = c.border })
  set("StatusLine", { fg = c.statusline_fg, bg = c.statusline_bg })
  set("StatusLineNC", { fg = c.fg_muted, bg = c.statusline_bg })
  set("TabLine", { fg = c.fg_muted, bg = c.tabline_bg })
  set("TabLineFill", { bg = c.tabline_bg })
  set("TabLineSel", { fg = c.fg, bg = c.bg, bold = true })
  set("WinBar", { fg = c.fg })
  set("WinBarNC", { fg = c.fg_muted })
  set("Title", { fg = c.accent, bold = true })
  set("Directory", { fg = c.accent, bold = true })
  set("NonText", { fg = c.fg_muted })
  set("Whitespace", { link = "NonText" })
  set("SpecialKey", { fg = c.fg_muted })
  set("Conceal", { fg = c.fg_muted })
  set("ModeMsg", { fg = c.accent })
  set("MoreMsg", { fg = c.accent })
  set("Question", { fg = c.accent })
  set("WarningMsg", { fg = c.yellow })
  set("ErrorMsg", { fg = c.red })
  set("MsgArea", { fg = c.fg_dim, bg = c.bg })
  set("MsgSeparator", { fg = c.border, bg = c.bg })
  set("QuickFixLine", { bold = true })
  set("WildMenu", { link = "PmenuSel" })
  set("SpellBad", { undercurl = true, sp = c.red })
  set("SpellCap", { undercurl = true, sp = c.blue })
  set("SpellLocal", { undercurl = true, sp = c.yellow })
  set("SpellRare", { undercurl = true, sp = c.cyan })

  -- Diagnostics & LSP UI
  set("DiagnosticError", { fg = c.red })
  set("DiagnosticWarn", { fg = c.yellow })
  set("DiagnosticInfo", { fg = c.blue })
  set("DiagnosticHint", { fg = c.cyan })
  set("DiagnosticOk", { fg = c.green })
  set("DiagnosticUnderlineError", { undercurl = true, sp = c.red })
  set("DiagnosticUnderlineWarn", { undercurl = true, sp = c.yellow })
  set("DiagnosticUnderlineInfo", { undercurl = true, sp = c.blue })
  set("DiagnosticUnderlineInformation", { undercurl = true, sp = c.blue })
  set("DiagnosticUnderlineHint", { undercurl = true, sp = c.cyan })
  set("DiagnosticUnnecessary", { link = "Comment" })
  set("LspInlayHint", { fg = c.fg_muted })
  set("LspInfoBorder", { fg = c.float_border, bold = true })
  set("LspSignatureActiveParameter", { bold = true })

  -- Diff & nvim_core plugins
  set("DiffAdd", { fg = c.fg, bg = c.diff_add_bg })
  set("DiffChange", { fg = c.fg, bg = c.diff_change_bg })
  set("DiffDelete", { fg = c.red, bg = c.diff_delete_bg, bold = true })
  set("DiffText", { fg = c.fg, bg = c.diff_text_bg })
  set("Added", { fg = c.green })
  set("Changed", { fg = c.yellow })
  set("Removed", { fg = c.red })
  set("NvimCoreGitAdd", { fg = c.green })
  set("NvimCoreGitChange", { fg = c.yellow })
  set("NvimCoreGitDelete", { fg = c.red })
  set("NvimCoreIndentLine", { fg = c.indent_line, nocombine = true })

  -- Standard Vim syntax groups
  set("Comment", { fg = c.comment, italic = italic_comments })
  set("Constant", { fg = c.constant })
  set("String", { fg = c.string })
  set("Character", { link = "Constant" })
  set("Number", { link = "Constant" })
  set("Boolean", { link = "Constant" })
  set("Float", { link = "Number" })
  set("Identifier", { fg = c.identifier })
  set("Function", { fg = c.func })
  set("Statement", { fg = c.keyword, bold = bold_keywords })
  set("Conditional", { link = "Statement" })
  set("Repeat", { link = "Statement" })
  set("Label", { fg = c.label })
  set("Operator", { fg = c.operator })
  set("Keyword", { link = "Statement" })
  set("Exception", { link = "Statement" })
  set("PreProc", { fg = c.preproc })
  set("Include", { link = "PreProc" })
  set("Define", { link = "PreProc" })
  set("Macro", { fg = c.macro })
  set("PreCondit", { link = "PreProc" })
  set("Type", { fg = c.type_name })
  set("StorageClass", { link = "Type" })
  set("Structure", { link = "Type" })
  set("Typedef", { link = "Type" })
  set("Special", { fg = c.special })
  set("SpecialChar", { link = "Special" })
  set("Tag", { fg = c.tag })
  set("Delimiter", { fg = c.delimiter })
  set("SpecialComment", { link = "Special" })
  set("Debug", { link = "Special" })
  set("Underlined", { underline = true })
  set("Ignore", { link = "Normal" })
  set("Error", { fg = c.red })
  set("Todo", { fg = c.yellow, bold = true })

  -- Tree-sitter captures
  set("@comment", { link = "Comment" })
  set("@comment.documentation", { link = "Comment" })
  set("@comment.todo", { link = "Todo" })
  set("@comment.error", { fg = c.red })
  set("@comment.warning", { fg = c.yellow })
  set("@comment.hint", { fg = c.cyan })
  set("@comment.info", { fg = c.blue })
  set("@comment.note", { fg = c.blue })
  set("@comment.ok", { fg = c.green })
  set("@variable", { fg = c.variable })
  set("@variable.builtin", { fg = c.var_builtin })
  set("@variable.parameter", { fg = c.variable })
  set("@variable.member", { fg = c.member })
  set("@constant", { link = "Constant" })
  set("@constant.builtin", { link = "Constant" })
  set("@constant.macro", { link = "Define" })
  set("@module", { fg = c.module })
  set("@module.builtin", { fg = c.type_name })
  set("@label", { link = "Label" })
  set("@string", { link = "String" })
  set("@string.escape", { link = "SpecialChar" })
  set("@string.special", { link = "SpecialChar" })
  set("@string.special.url", { fg = c.url, underline = true })
  set("@character", { link = "Character" })
  set("@boolean", { link = "Boolean" })
  set("@number", { link = "Number" })
  set("@number.float", { link = "Float" })
  set("@type", { link = "Type" })
  set("@type.builtin", { link = "Type" })
  set("@type.definition", { link = "Typedef" })
  set("@attribute", { fg = c.attribute })
  set("@attribute.builtin", { fg = c.attribute })
  set("@property", { fg = c.identifier })
  set("@function", { link = "Function" })
  set("@function.builtin", { fg = c.func_builtin })
  set("@function.call", { fg = c.func_call })
  set("@function.macro", { link = "Macro" })
  set("@function.method", { link = "Function" })
  set("@function.method.call", { fg = c.func_call })
  set("@constructor", { link = "Special" })
  set("@operator", { link = "Operator" })
  set("@keyword", { link = "Keyword" })
  set("@keyword.coroutine", { link = "Keyword" })
  set("@keyword.function", { link = "Keyword" })
  set("@keyword.operator", { link = "Keyword" })
  set("@keyword.import", { link = "Include" })
  set("@keyword.type", { link = "Keyword" })
  set("@keyword.modifier", { link = "Keyword" })
  set("@keyword.repeat", { link = "Repeat" })
  set("@keyword.return", { link = "Keyword" })
  set("@keyword.exception", { link = "Exception" })
  set("@keyword.conditional", { link = "Conditional" })
  set("@keyword.directive", { link = "Define" })
  set("@keyword.storage", { link = "StorageClass" })
  set("@punctuation.delimiter", { fg = c.delimiter })
  set("@punctuation.bracket", { fg = c.bracket })
  set("@punctuation.special", { fg = c.special })
  set("@tag", { link = "Tag" })
  set("@tag.attribute", { fg = c.tag_attr })
  set("@tag.delimiter", { fg = c.delimiter })
  set("@markup.heading", { fg = c.accent, bold = true })
  set("@markup.strong", { bold = true })
  set("@markup.italic", { italic = true })
  set("@markup.underline", { underline = true })
  set("@markup.raw", { fg = c.string })
  set("@markup.link", { fg = c.url, underline = true })
  set("@diff.plus", { fg = c.green })
  set("@diff.minus", { fg = c.red })
  set("@diff.delta", { fg = c.yellow })

  -- LSP semantic tokens (rust-analyzer friendly)
  set("@lsp.type.namespace", { link = "@module" })
  set("@lsp.type.type", { link = "@type" })
  set("@lsp.type.class", { link = "@type" })
  set("@lsp.type.enum", { link = "@type" })
  set("@lsp.type.interface", { link = "@type" })
  set("@lsp.type.struct", { link = "@type" })
  set("@lsp.type.typeParameter", { fg = c.type_name })
  set("@lsp.type.parameter", { link = "@variable.parameter" })
  set("@lsp.type.variable", { link = "@variable" })
  set("@lsp.type.property", { link = "@property" })
  set("@lsp.type.enumMember", { fg = c.constant })
  set("@lsp.type.function", { link = "@function" })
  set("@lsp.type.method", { link = "@function.method" })
  set("@lsp.type.macro", { link = "@function.macro" })
  set("@lsp.type.keyword", { link = "@keyword" })
  set("@lsp.type.comment", { link = "@comment" })
  set("@lsp.type.string", { link = "@string" })
  set("@lsp.type.number", { link = "@number" })
  set("@lsp.type.operator", { link = "@operator" })
  set("@lsp.type.attribute", { link = "@attribute" })
  set("@lsp.type.lifetime", { fg = c.lifetime, italic = true })

  -- User overrides (highest priority)
  if spec.overrides then
    for group, opts in pairs(spec.overrides) do
      set(group, opts)
    end
  end
end

--- 基于已有主题做增量扩展，返回新的 `NvimCoreThemeSpec`。
---@param base NvimCoreThemeSpec 基础主题
---@param patch { name?: string, background?: NvimCoreBackground, italic_comments?: boolean, bold_keywords?: boolean, palette?: table<string, any>, overrides?: table<string, NvimCoreHighlight> } 增量覆盖项
---@return NvimCoreThemeSpec
function M.extend(base, patch)
  local merged_palette = vim.tbl_extend("force", {}, base.palette, patch.palette or {})
  local merged_overrides = vim.tbl_extend("force", {}, base.overrides or {}, patch.overrides or {})
  return {
    name = patch.name or base.name,
    background = patch.background or base.background,
    italic_comments = patch.italic_comments ~= nil and patch.italic_comments or base.italic_comments,
    bold_keywords = patch.bold_keywords ~= nil and patch.bold_keywords or base.bold_keywords,
    palette = merged_palette,
    overrides = merged_overrides,
  }
end

return M
