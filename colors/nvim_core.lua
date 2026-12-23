-- Zed One Dark-inspired colorscheme for nvim_core (zero third-party plugins).

vim.cmd("highlight clear")
if vim.fn.exists("syntax_on") == 1 then
  vim.cmd("syntax reset")
end

vim.g.colors_name = "nvim_core"
vim.o.termguicolors = true
vim.o.background = "dark"

local p = {
  bg = "#1e2127",
  bg_alt = "#181a1f",
  bg_float = "#21252b",
  bg_line = "#242830",
  bg_sel = "#2f3542",
  bg_search = "#3e4452",
  border = "#3b4048",

  fg = "#dce0e5",
  fg_dim = "#adb4be",
  fg_muted = "#636a76",
  comment = "#5d636f",

  purple = "#c678dd",
  blue = "#73ade9",
  cyan = "#56b6c2",
  green = "#a1c181",
  yellow = "#e5c07b",
  orange = "#d19a66",
  red = "#e06c75",
}

local set = function(group, opts)
  vim.api.nvim_set_hl(0, group, opts)
end

-- Core editor UI
set("Normal", { fg = p.fg, bg = p.bg })
set("NormalNC", { fg = p.fg_dim, bg = p.bg })
set("NormalFloat", { fg = p.fg, bg = p.bg_float })
set("FloatBorder", { fg = p.border, bg = p.bg_float })
set("FloatTitle", { fg = p.blue, bg = p.bg_float, bold = true })
set("EndOfBuffer", { fg = p.bg, bg = p.bg })
set("CursorLine", { bg = p.bg_line })
set("CursorColumn", { bg = p.bg_line })
set("ColorColumn", { bg = p.bg_line })
set("LineNr", { fg = p.fg_muted })
set("CursorLineNr", { fg = p.fg, bold = true })
set("SignColumn", { fg = p.fg_muted, bg = p.bg })
set("WinSeparator", { fg = p.border, bg = p.bg })
set("Visual", { bg = p.bg_sel })
set("Search", { fg = p.bg, bg = p.yellow })
set("IncSearch", { fg = p.bg, bg = p.orange, bold = true })
set("CurSearch", { fg = p.bg, bg = p.orange, bold = true })
set("MatchParen", { fg = p.blue, bg = p.bg_search, bold = true })
set("Pmenu", { fg = p.fg, bg = p.bg_float })
set("PmenuSel", { fg = p.fg, bg = p.bg_sel, bold = true })
set("PmenuSbar", { bg = p.bg_alt })
set("PmenuThumb", { bg = p.border })
set("StatusLine", { fg = p.fg_dim, bg = p.bg_alt })
set("StatusLineNC", { fg = p.fg_muted, bg = p.bg_alt })
set("TabLine", { fg = p.fg_muted, bg = p.bg_alt })
set("TabLineFill", { bg = p.bg_alt })
set("TabLineSel", { fg = p.fg, bg = p.bg, bold = true })
set("Title", { fg = p.blue, bold = true })
set("Directory", { fg = p.blue })
set("NonText", { fg = p.fg_muted })
set("SpecialKey", { fg = p.fg_muted })
set("MsgArea", { fg = p.fg_dim, bg = p.bg })

-- Diagnostics
set("DiagnosticError", { fg = p.red })
set("DiagnosticWarn", { fg = p.yellow })
set("DiagnosticInfo", { fg = p.blue })
set("DiagnosticHint", { fg = p.cyan })
set("DiagnosticOk", { fg = p.green })
set("DiagnosticUnderlineError", { undercurl = true, sp = p.red })
set("DiagnosticUnderlineWarn", { undercurl = true, sp = p.yellow })
set("DiagnosticUnderlineInfo", { undercurl = true, sp = p.blue })
set("DiagnosticUnderlineHint", { undercurl = true, sp = p.cyan })

-- Diff
set("DiffAdd", { fg = p.green, bg = "#243026" })
set("DiffChange", { fg = p.yellow, bg = "#302c22" })
set("DiffDelete", { fg = p.red, bg = "#332224" })
set("DiffText", { fg = p.fg, bg = "#3d3728" })
set("Added", { fg = p.green })
set("Changed", { fg = p.yellow })
set("Removed", { fg = p.red })

-- Standard Vim syntax groups (fallback when Tree-sitter is off)
set("Comment", { fg = p.comment, italic = true })
set("Constant", { fg = p.orange })
set("String", { fg = p.green })
set("Character", { fg = p.green })
set("Number", { fg = p.orange })
set("Boolean", { fg = p.orange })
set("Float", { fg = p.orange })
set("Identifier", { fg = p.fg })
set("Function", { fg = p.blue })
set("Statement", { fg = p.purple })
set("Conditional", { fg = p.purple })
set("Repeat", { fg = p.purple })
set("Label", { fg = p.purple })
set("Operator", { fg = p.cyan })
set("Keyword", { fg = p.purple })
set("Exception", { fg = p.purple })
set("PreProc", { fg = p.cyan })
set("Include", { fg = p.purple })
set("Define", { fg = p.purple })
set("Macro", { fg = p.cyan })
set("PreCondit", { fg = p.cyan })
set("Type", { fg = p.yellow })
set("StorageClass", { fg = p.purple })
set("Structure", { fg = p.yellow })
set("Typedef", { fg = p.yellow })
set("Special", { fg = p.cyan })
set("Delimiter", { fg = p.fg_dim })
set("Error", { fg = p.red })
set("Todo", { fg = p.yellow, bold = true })

-- Tree-sitter captures (Zed One Dark hierarchy)
set("@comment", { fg = p.comment, italic = true })
set("@comment.documentation", { fg = p.comment, italic = true })
set("@variable", { fg = p.fg })
set("@variable.builtin", { fg = p.red })
set("@variable.parameter", { fg = p.fg })
set("@variable.member", { fg = p.red })
set("@constant", { fg = p.orange })
set("@constant.builtin", { fg = p.orange })
set("@constant.macro", { fg = p.cyan })
set("@module", { fg = p.fg_dim })
set("@module.builtin", { fg = p.yellow })
set("@label", { fg = p.red })
set("@string", { fg = p.green })
set("@string.escape", { fg = p.cyan })
set("@string.special", { fg = p.cyan })
set("@character", { fg = p.green })
set("@boolean", { fg = p.orange })
set("@number", { fg = p.orange })
set("@number.float", { fg = p.orange })
set("@type", { fg = p.yellow })
set("@type.builtin", { fg = p.yellow })
set("@type.definition", { fg = p.yellow })
set("@attribute", { fg = p.cyan })
set("@attribute.builtin", { fg = p.cyan })
set("@property", { fg = p.red })
set("@function", { fg = p.blue })
set("@function.builtin", { fg = p.cyan })
set("@function.call", { fg = p.blue })
set("@function.macro", { fg = p.cyan })
set("@function.method", { fg = p.blue })
set("@function.method.call", { fg = p.blue })
set("@constructor", { fg = p.yellow })
set("@operator", { fg = p.cyan })
set("@keyword", { fg = p.purple })
set("@keyword.coroutine", { fg = p.purple })
set("@keyword.function", { fg = p.purple })
set("@keyword.operator", { fg = p.purple })
set("@keyword.import", { fg = p.purple })
set("@keyword.type", { fg = p.purple })
set("@keyword.modifier", { fg = p.purple })
set("@keyword.repeat", { fg = p.purple })
set("@keyword.return", { fg = p.purple })
set("@keyword.exception", { fg = p.purple })
set("@keyword.conditional", { fg = p.purple })
set("@punctuation.delimiter", { fg = p.fg_dim })
set("@punctuation.bracket", { fg = p.fg_dim })
set("@punctuation.special", { fg = p.cyan })
set("@tag", { fg = p.red })
set("@tag.attribute", { fg = p.orange })
set("@tag.delimiter", { fg = p.fg_dim })
set("@markup.heading", { fg = p.blue, bold = true })
set("@markup.strong", { bold = true })
set("@markup.italic", { italic = true })
set("@markup.raw", { fg = p.green })
set("@markup.link", { fg = p.cyan, underline = true })

-- LSP semantic tokens (blend cleanly with Tree-sitter for rust-analyzer)
set("@lsp.type.namespace", { link = "@module" })
set("@lsp.type.type", { link = "@type" })
set("@lsp.type.class", { link = "@type" })
set("@lsp.type.enum", { link = "@type" })
set("@lsp.type.interface", { link = "@type" })
set("@lsp.type.struct", { link = "@type" })
set("@lsp.type.typeParameter", { fg = p.yellow })
set("@lsp.type.parameter", { link = "@variable.parameter" })
set("@lsp.type.variable", { link = "@variable" })
set("@lsp.type.property", { link = "@property" })
set("@lsp.type.enumMember", { fg = p.orange })
set("@lsp.type.function", { link = "@function" })
set("@lsp.type.method", { link = "@function.method" })
set("@lsp.type.macro", { link = "@function.macro" })
set("@lsp.type.keyword", { link = "@keyword" })
set("@lsp.type.comment", { link = "@comment" })
set("@lsp.type.string", { link = "@string" })
set("@lsp.type.number", { link = "@number" })
set("@lsp.type.operator", { link = "@operator" })
set("@lsp.type.attribute", { link = "@attribute" })
set("@lsp.type.lifetime", { fg = p.orange, italic = true })
