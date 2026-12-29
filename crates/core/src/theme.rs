//! Strongly-typed colorscheme specification, validation, and highlight resolver (zero `mlua`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Hexadecimal RGB color string (`#RRGGBB`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Color(pub String);

impl Color {
    pub fn new(hex: impl Into<String>) -> Self {
        Self(hex.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns `true` if the value matches `#RRGGBB`.
    pub fn is_valid_hex(&self) -> bool {
        let bytes = self.0.as_bytes();
        bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
    }
}

/// Editor background polarity (`dark` or `light`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    #[default]
    Dark,
    Light,
}

impl Background {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

/// Style attributes for a single Neovim highlight group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HighlightStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sp: Option<Color>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undercurl: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverse: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nocombine: Option<bool>,
}

impl HighlightStyle {
    pub fn fg(color: &Color) -> Self {
        Self {
            fg: Some(color.clone()),
            ..Self::default()
        }
    }

    pub fn bg(color: &Color) -> Self {
        Self {
            bg: Some(color.clone()),
            ..Self::default()
        }
    }

    pub fn fg_bg(fg: &Color, bg: &Color) -> Self {
        Self {
            fg: Some(fg.clone()),
            bg: Some(bg.clone()),
            ..Self::default()
        }
    }

    pub fn link(target: impl Into<String>) -> Self {
        Self {
            link: Some(target.into()),
            ..Self::default()
        }
    }

    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold.then_some(true);
        self
    }

    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic.then_some(true);
        self
    }

    pub fn with_underline(mut self, underline: bool) -> Self {
        self.underline = underline.then_some(true);
        self
    }

    pub fn with_undercurl(mut self, sp: &Color) -> Self {
        self.undercurl = Some(true);
        self.sp = Some(sp.clone());
        self
    }

    pub fn with_reverse(mut self, reverse: bool) -> Self {
        self.reverse = reverse.then_some(true);
        self
    }

    pub fn with_nocombine(mut self, nocombine: bool) -> Self {
        self.nocombine = nocombine.then_some(true);
        self
    }
}

/// Semantic color palette driving UI, diagnostics, syntax, Tree-sitter, and LSP highlights.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    // Required background & surface layers
    pub bg: Color,
    pub bg_alt: Color,
    pub bg_float: Color,
    pub bg_line: Color,
    pub bg_sel: Color,
    pub bg_search: Color,
    pub border: Color,

    // Required foreground layers
    pub fg: Color,
    pub fg_dim: Color,
    pub fg_muted: Color,
    pub comment: Color,

    // Required core accents
    pub red: Color,
    pub green: Color,
    pub yellow: Color,
    pub blue: Color,
    pub purple: Color,
    pub cyan: Color,
    pub orange: Color,

    // Optional UI refinements (derived from core palette when omitted)
    #[serde(default)]
    pub accent: Option<Color>,
    #[serde(default)]
    pub float_border: Option<Color>,
    #[serde(default)]
    pub statusline_fg: Option<Color>,
    #[serde(default)]
    pub statusline_bg: Option<Color>,
    #[serde(default)]
    pub tabline_bg: Option<Color>,
    #[serde(default)]
    pub search_fg: Option<Color>,
    #[serde(default)]
    pub diff_add_bg: Option<Color>,
    #[serde(default)]
    pub diff_change_bg: Option<Color>,
    #[serde(default)]
    pub diff_delete_bg: Option<Color>,
    #[serde(default)]
    pub diff_text_bg: Option<Color>,
    #[serde(default)]
    pub indent_line: Option<Color>,

    // Optional syntax refinements
    #[serde(default)]
    pub keyword: Option<Color>,
    #[serde(default)]
    pub string: Option<Color>,
    #[serde(default)]
    pub constant: Option<Color>,
    #[serde(default)]
    pub identifier: Option<Color>,
    #[serde(default)]
    pub func: Option<Color>,
    #[serde(default)]
    pub func_call: Option<Color>,
    #[serde(default)]
    pub func_builtin: Option<Color>,
    #[serde(default)]
    pub type_name: Option<Color>,
    #[serde(default)]
    pub special: Option<Color>,
    #[serde(default)]
    pub delimiter: Option<Color>,
    #[serde(default)]
    pub bracket: Option<Color>,
    #[serde(default)]
    pub attribute: Option<Color>,
    #[serde(default)]
    pub operator: Option<Color>,
    #[serde(default)]
    pub variable: Option<Color>,
    #[serde(default)]
    pub var_builtin: Option<Color>,
    #[serde(default)]
    pub member: Option<Color>,
    #[serde(default)]
    pub module: Option<Color>,
    #[serde(default)]
    pub label: Option<Color>,
    #[serde(default)]
    pub preproc: Option<Color>,
    #[serde(default)]
    pub macro_call: Option<Color>,
    #[serde(default)]
    pub tag: Option<Color>,
    #[serde(default)]
    pub tag_attr: Option<Color>,
    #[serde(default)]
    pub url: Option<Color>,
    #[serde(default)]
    pub lifetime: Option<Color>,

    // Optional 16-entry terminal ANSI palette (`terminal_color_0..15`)
    #[serde(default)]
    pub terminal: Option<Vec<Color>>,
}

impl Palette {
    /// Validate required palette colors are valid `#RRGGBB` hex strings.
    pub fn validate(&self) -> Result<(), String> {
        let required: [(&str, &Color); 18] = [
            ("bg", &self.bg),
            ("bg_alt", &self.bg_alt),
            ("bg_float", &self.bg_float),
            ("bg_line", &self.bg_line),
            ("bg_sel", &self.bg_sel),
            ("bg_search", &self.bg_search),
            ("border", &self.border),
            ("fg", &self.fg),
            ("fg_dim", &self.fg_dim),
            ("fg_muted", &self.fg_muted),
            ("comment", &self.comment),
            ("red", &self.red),
            ("green", &self.green),
            ("yellow", &self.yellow),
            ("blue", &self.blue),
            ("purple", &self.purple),
            ("cyan", &self.cyan),
            ("orange", &self.orange),
        ];
        for (name, color) in required {
            if !color.is_valid_hex() {
                return Err(format!(
                    "palette.{name} must be a #RRGGBB hex color, got '{}'",
                    color.0
                ));
            }
        }
        Ok(())
    }
}

fn default_true() -> bool {
    true
}

/// Complete strongly-typed theme specification (used by both built-in Rust themes and TOML files).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeSpec {
    pub name: String,
    #[serde(default)]
    pub background: Background,
    pub palette: Palette,
    #[serde(default = "default_true")]
    pub italic_comments: bool,
    #[serde(default)]
    pub bold_keywords: bool,
    #[serde(default)]
    pub overrides: BTreeMap<String, HighlightStyle>,
}

/// Single resolved highlight group ready to apply via `nvim_set_hl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightEntry {
    pub group: String,
    pub style: HighlightStyle,
}

/// Fully expanded theme payload returned by [`resolve_theme`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTheme {
    pub name: String,
    pub background: &'static str,
    pub terminal_colors: Vec<String>,
    pub highlights: Vec<HighlightEntry>,
}

/// Expand a [`ThemeSpec`] into concrete Neovim highlight entries and terminal colors.
pub fn resolve_theme(spec: &ThemeSpec) -> ResolvedTheme {
    let p = &spec.palette;
    let accent = p.accent.as_ref().unwrap_or(&p.blue);
    let float_border = p.float_border.as_ref().unwrap_or(&p.border);
    let statusline_fg = p.statusline_fg.as_ref().unwrap_or(&p.fg_dim);
    let statusline_bg = p.statusline_bg.as_ref().unwrap_or(&p.bg_alt);
    let tabline_bg = p.tabline_bg.as_ref().unwrap_or(&p.bg_alt);
    let search_fg = p.search_fg.as_ref().unwrap_or(&p.bg);
    let default_diff_add = Color::new("#21382c");
    let diff_add_bg = p.diff_add_bg.as_ref().unwrap_or(&default_diff_add);
    let diff_change_bg = p.diff_change_bg.as_ref().unwrap_or(&p.bg_line);
    let diff_text_bg = p.diff_text_bg.as_ref().unwrap_or(&p.bg_sel);
    let indent_line = p.indent_line.as_ref().unwrap_or(&p.border);

    let keyword = p.keyword.as_ref().unwrap_or(&p.purple);
    let string = p.string.as_ref().unwrap_or(&p.green);
    let constant = p.constant.as_ref().unwrap_or(&p.orange);
    let identifier = p.identifier.as_ref().unwrap_or(&p.fg);
    let func = p.func.as_ref().unwrap_or(&p.blue);
    let func_call = p.func_call.as_ref().unwrap_or(func);
    let func_builtin = p.func_builtin.as_ref().unwrap_or(&p.cyan);
    let type_name = p.type_name.as_ref().unwrap_or(&p.yellow);
    let special = p.special.as_ref().unwrap_or(&p.cyan);
    let delimiter = p.delimiter.as_ref().unwrap_or(&p.fg_dim);
    let bracket = p.bracket.as_ref().unwrap_or(delimiter);
    let attribute = p.attribute.as_ref().unwrap_or(&p.cyan);
    let operator = p.operator.as_ref().unwrap_or(&p.cyan);
    let variable = p.variable.as_ref().unwrap_or(&p.fg);
    let var_builtin = p.var_builtin.as_ref().unwrap_or(&p.red);
    let member = p.member.as_ref().unwrap_or(variable);
    let module = p.module.as_ref().unwrap_or(&p.fg_dim);
    let label = p.label.as_ref().unwrap_or(&p.red);
    let preproc = p.preproc.as_ref().unwrap_or(keyword);
    let macro_call = p.macro_call.as_ref().unwrap_or(&p.cyan);
    let tag = p.tag.as_ref().unwrap_or(&p.red);
    let tag_attr = p.tag_attr.as_ref().unwrap_or(&p.orange);
    let url = p.url.as_ref().unwrap_or(&p.cyan);
    let lifetime = p.lifetime.as_ref().unwrap_or(&p.orange);

    let mut map: BTreeMap<String, HighlightStyle> = BTreeMap::new();
    let mut put = |group: &str, style: HighlightStyle| {
        map.insert(group.to_string(), style);
    };

    // Core editor UI
    put("Normal", HighlightStyle::fg_bg(&p.fg, &p.bg));
    put("NormalNC", HighlightStyle::fg_bg(&p.fg_dim, &p.bg));
    put("NormalFloat", HighlightStyle::fg_bg(&p.fg, &p.bg_float));
    put(
        "FloatBorder",
        HighlightStyle::fg_bg(float_border, &p.bg_float),
    );
    put(
        "FloatTitle",
        HighlightStyle::fg_bg(accent, &p.bg_float).with_bold(true),
    );
    put("FloatFooter", HighlightStyle::fg_bg(accent, &p.bg_float));
    put("EndOfBuffer", HighlightStyle::fg_bg(&p.bg, &p.bg));
    put("Cursor", HighlightStyle::default().with_reverse(true));
    put("lCursor", HighlightStyle::link("Cursor"));
    put("CursorIM", HighlightStyle::link("Cursor"));
    put("TermCursor", HighlightStyle::link("Cursor"));
    put("CursorLine", HighlightStyle::bg(&p.bg_line));
    put("CursorColumn", HighlightStyle::link("CursorLine"));
    put("ColorColumn", HighlightStyle::bg(&p.bg_line));
    put("LineNr", HighlightStyle::fg(&p.fg_muted));
    put("LineNrAbove", HighlightStyle::link("LineNr"));
    put("LineNrBelow", HighlightStyle::link("LineNr"));
    put("CursorLineNr", HighlightStyle::fg(accent).with_bold(true));
    put("CursorLineFold", HighlightStyle::fg(&p.fg));
    put("CursorLineSign", HighlightStyle::link("CursorLineNr"));
    put("SignColumn", HighlightStyle::fg_bg(&p.fg_muted, &p.bg));
    put("FoldColumn", HighlightStyle::fg_bg(&p.fg_muted, &p.bg));
    put("Folded", HighlightStyle::fg(&p.fg_muted));
    put("WinSeparator", HighlightStyle::fg_bg(&p.border, &p.bg));
    put("Visual", HighlightStyle::bg(&p.bg_sel));
    put("VisualNOS", HighlightStyle::link("Visual"));
    put("Search", HighlightStyle::fg_bg(search_fg, &p.bg_search));
    put(
        "IncSearch",
        HighlightStyle::fg_bg(search_fg, &p.orange).with_bold(true),
    );
    put(
        "CurSearch",
        HighlightStyle::fg_bg(search_fg, &p.orange).with_bold(true),
    );
    put("Substitute", HighlightStyle::link("Title"));
    put(
        "MatchParen",
        HighlightStyle::fg_bg(accent, &p.bg_search).with_bold(true),
    );
    put("Pmenu", HighlightStyle::fg_bg(&p.fg, &p.bg_float));
    put(
        "PmenuSel",
        HighlightStyle::fg_bg(&p.bg, accent).with_bold(true),
    );
    put("PmenuKind", HighlightStyle::link("Pmenu"));
    put("PmenuKindSel", HighlightStyle::link("PmenuSel"));
    put("PmenuExtra", HighlightStyle::link("Pmenu"));
    put("PmenuExtraSel", HighlightStyle::link("PmenuSel"));
    put("PmenuSbar", HighlightStyle::bg(&p.bg_alt));
    put("PmenuThumb", HighlightStyle::bg(&p.border));
    put(
        "StatusLine",
        HighlightStyle::fg_bg(statusline_fg, statusline_bg),
    );
    put(
        "StatusLineNC",
        HighlightStyle::fg_bg(&p.fg_muted, statusline_bg),
    );
    put("TabLine", HighlightStyle::fg_bg(&p.fg_muted, tabline_bg));
    put("TabLineFill", HighlightStyle::bg(tabline_bg));
    put(
        "TabLineSel",
        HighlightStyle::fg_bg(&p.fg, &p.bg).with_bold(true),
    );
    put("WinBar", HighlightStyle::fg(&p.fg));
    put("WinBarNC", HighlightStyle::fg(&p.fg_muted));
    put("Title", HighlightStyle::fg(accent).with_bold(true));
    put("Directory", HighlightStyle::fg(accent).with_bold(true));
    put("NonText", HighlightStyle::fg(&p.fg_muted));
    put("Whitespace", HighlightStyle::link("NonText"));
    put("SpecialKey", HighlightStyle::fg(&p.fg_muted));
    put("Conceal", HighlightStyle::fg(&p.fg_muted));
    put("ModeMsg", HighlightStyle::fg(accent));
    put("MoreMsg", HighlightStyle::fg(accent));
    put("Question", HighlightStyle::fg(accent));
    put("WarningMsg", HighlightStyle::fg(&p.yellow));
    put("ErrorMsg", HighlightStyle::fg(&p.red));
    put("MsgArea", HighlightStyle::fg_bg(&p.fg_dim, &p.bg));
    put("MsgSeparator", HighlightStyle::fg_bg(&p.border, &p.bg));
    put("QuickFixLine", HighlightStyle::default().with_bold(true));
    put("WildMenu", HighlightStyle::link("PmenuSel"));
    put("SpellBad", HighlightStyle::default().with_undercurl(&p.red));
    put(
        "SpellCap",
        HighlightStyle::default().with_undercurl(&p.blue),
    );
    put(
        "SpellLocal",
        HighlightStyle::default().with_undercurl(&p.yellow),
    );
    put(
        "SpellRare",
        HighlightStyle::default().with_undercurl(&p.cyan),
    );

    // Diagnostics & LSP UI
    put("DiagnosticError", HighlightStyle::fg(&p.red));
    put("DiagnosticWarn", HighlightStyle::fg(&p.yellow));
    put("DiagnosticInfo", HighlightStyle::fg(&p.blue));
    put("DiagnosticHint", HighlightStyle::fg(&p.cyan));
    put("DiagnosticOk", HighlightStyle::fg(&p.green));
    put(
        "DiagnosticUnderlineError",
        HighlightStyle::default().with_undercurl(&p.red),
    );
    put(
        "DiagnosticUnderlineWarn",
        HighlightStyle::default().with_undercurl(&p.yellow),
    );
    put(
        "DiagnosticUnderlineInfo",
        HighlightStyle::default().with_undercurl(&p.blue),
    );
    put(
        "DiagnosticUnderlineInformation",
        HighlightStyle::default().with_undercurl(&p.blue),
    );
    put(
        "DiagnosticUnderlineHint",
        HighlightStyle::default().with_undercurl(&p.cyan),
    );
    put("DiagnosticUnnecessary", HighlightStyle::link("Comment"));
    put("LspInlayHint", HighlightStyle::fg(&p.fg_muted));
    put(
        "LspInfoBorder",
        HighlightStyle::fg(float_border).with_bold(true),
    );
    put(
        "LspSignatureActiveParameter",
        HighlightStyle::default().with_bold(true),
    );

    // Diff & nvim_core plugins
    put("DiffAdd", HighlightStyle::fg_bg(&p.fg, diff_add_bg));
    put("DiffChange", HighlightStyle::fg_bg(&p.fg, diff_change_bg));
    let mut diff_del = HighlightStyle::fg(&p.red).with_bold(true);
    diff_del.bg = p.diff_delete_bg.clone();
    put("DiffDelete", diff_del);
    put("DiffText", HighlightStyle::fg_bg(&p.fg, diff_text_bg));
    put("Added", HighlightStyle::fg(&p.green));
    put("Changed", HighlightStyle::fg(&p.yellow));
    put("Removed", HighlightStyle::fg(&p.red));
    put("NvimCoreGitAdd", HighlightStyle::fg(&p.green));
    put("NvimCoreGitChange", HighlightStyle::fg(&p.yellow));
    put("NvimCoreGitDelete", HighlightStyle::fg(&p.red));
    put(
        "NvimCoreIndentLine",
        HighlightStyle::fg(indent_line).with_nocombine(true),
    );

    // Standard Vim syntax groups
    put(
        "Comment",
        HighlightStyle::fg(&p.comment).with_italic(spec.italic_comments),
    );
    put("Constant", HighlightStyle::fg(constant));
    put("String", HighlightStyle::fg(string));
    put("Character", HighlightStyle::link("Constant"));
    put("Number", HighlightStyle::link("Constant"));
    put("Boolean", HighlightStyle::link("Constant"));
    put("Float", HighlightStyle::link("Number"));
    put("Identifier", HighlightStyle::fg(identifier));
    put("Function", HighlightStyle::fg(func));
    put(
        "Statement",
        HighlightStyle::fg(keyword).with_bold(spec.bold_keywords),
    );
    put("Conditional", HighlightStyle::link("Statement"));
    put("Repeat", HighlightStyle::link("Statement"));
    put("Label", HighlightStyle::fg(label));
    put("Operator", HighlightStyle::fg(operator));
    put("Keyword", HighlightStyle::link("Statement"));
    put("Exception", HighlightStyle::link("Statement"));
    put("PreProc", HighlightStyle::fg(preproc));
    put("Include", HighlightStyle::link("PreProc"));
    put("Define", HighlightStyle::link("PreProc"));
    put("Macro", HighlightStyle::fg(macro_call));
    put("PreCondit", HighlightStyle::link("PreProc"));
    put("Type", HighlightStyle::fg(type_name));
    put("StorageClass", HighlightStyle::link("Type"));
    put("Structure", HighlightStyle::link("Type"));
    put("Typedef", HighlightStyle::link("Type"));
    put("Special", HighlightStyle::fg(special));
    put("SpecialChar", HighlightStyle::link("Special"));
    put("Tag", HighlightStyle::fg(tag));
    put("Delimiter", HighlightStyle::fg(delimiter));
    put("SpecialComment", HighlightStyle::link("Special"));
    put("Debug", HighlightStyle::link("Special"));
    put("Underlined", HighlightStyle::default().with_underline(true));
    put("Ignore", HighlightStyle::link("Normal"));
    put("Error", HighlightStyle::fg(&p.red));
    put("Todo", HighlightStyle::fg(&p.yellow).with_bold(true));

    // Tree-sitter captures
    put("@comment", HighlightStyle::link("Comment"));
    put("@comment.documentation", HighlightStyle::link("Comment"));
    put("@comment.todo", HighlightStyle::link("Todo"));
    put("@comment.error", HighlightStyle::fg(&p.red));
    put("@comment.warning", HighlightStyle::fg(&p.yellow));
    put("@comment.hint", HighlightStyle::fg(&p.cyan));
    put("@comment.info", HighlightStyle::fg(&p.blue));
    put("@comment.note", HighlightStyle::fg(&p.blue));
    put("@comment.ok", HighlightStyle::fg(&p.green));
    put("@variable", HighlightStyle::fg(variable));
    put("@variable.builtin", HighlightStyle::fg(var_builtin));
    put("@variable.parameter", HighlightStyle::fg(variable));
    put("@variable.member", HighlightStyle::fg(member));
    put("@constant", HighlightStyle::link("Constant"));
    put("@constant.builtin", HighlightStyle::link("Constant"));
    put("@constant.macro", HighlightStyle::link("Define"));
    put("@module", HighlightStyle::fg(module));
    put("@module.builtin", HighlightStyle::fg(type_name));
    put("@label", HighlightStyle::link("Label"));
    put("@string", HighlightStyle::link("String"));
    put("@string.escape", HighlightStyle::link("SpecialChar"));
    put("@string.special", HighlightStyle::link("SpecialChar"));
    put(
        "@string.special.url",
        HighlightStyle::fg(url).with_underline(true),
    );
    put("@character", HighlightStyle::link("Character"));
    put("@boolean", HighlightStyle::link("Boolean"));
    put("@number", HighlightStyle::link("Number"));
    put("@number.float", HighlightStyle::link("Float"));
    put("@type", HighlightStyle::link("Type"));
    put("@type.builtin", HighlightStyle::link("Type"));
    put("@type.definition", HighlightStyle::link("Typedef"));
    put("@attribute", HighlightStyle::fg(attribute));
    put("@attribute.builtin", HighlightStyle::fg(attribute));
    put("@property", HighlightStyle::fg(identifier));
    put("@function", HighlightStyle::link("Function"));
    put("@function.builtin", HighlightStyle::fg(func_builtin));
    put("@function.call", HighlightStyle::fg(func_call));
    put("@function.macro", HighlightStyle::link("Macro"));
    put("@function.method", HighlightStyle::link("Function"));
    put("@function.method.call", HighlightStyle::fg(func_call));
    put("@constructor", HighlightStyle::link("Special"));
    put("@operator", HighlightStyle::link("Operator"));
    put("@keyword", HighlightStyle::link("Keyword"));
    put("@keyword.coroutine", HighlightStyle::link("Keyword"));
    put("@keyword.function", HighlightStyle::link("Keyword"));
    put("@keyword.operator", HighlightStyle::link("Keyword"));
    put("@keyword.import", HighlightStyle::link("Include"));
    put("@keyword.type", HighlightStyle::link("Keyword"));
    put("@keyword.modifier", HighlightStyle::link("Keyword"));
    put("@keyword.repeat", HighlightStyle::link("Repeat"));
    put("@keyword.return", HighlightStyle::link("Keyword"));
    put("@keyword.exception", HighlightStyle::link("Exception"));
    put("@keyword.conditional", HighlightStyle::link("Conditional"));
    put("@keyword.directive", HighlightStyle::link("Define"));
    put("@keyword.storage", HighlightStyle::link("StorageClass"));
    put("@punctuation.delimiter", HighlightStyle::fg(delimiter));
    put("@punctuation.bracket", HighlightStyle::fg(bracket));
    put("@punctuation.special", HighlightStyle::fg(special));
    put("@tag", HighlightStyle::link("Tag"));
    put("@tag.attribute", HighlightStyle::fg(tag_attr));
    put("@tag.delimiter", HighlightStyle::fg(delimiter));
    put(
        "@markup.heading",
        HighlightStyle::fg(accent).with_bold(true),
    );
    put("@markup.strong", HighlightStyle::default().with_bold(true));
    put(
        "@markup.italic",
        HighlightStyle::default().with_italic(true),
    );
    put(
        "@markup.underline",
        HighlightStyle::default().with_underline(true),
    );
    put("@markup.raw", HighlightStyle::fg(string));
    put("@markup.link", HighlightStyle::fg(url).with_underline(true));
    put("@diff.plus", HighlightStyle::fg(&p.green));
    put("@diff.minus", HighlightStyle::fg(&p.red));
    put("@diff.delta", HighlightStyle::fg(&p.yellow));

    // LSP semantic tokens
    put("@lsp.type.namespace", HighlightStyle::link("@module"));
    put("@lsp.type.type", HighlightStyle::link("@type"));
    put("@lsp.type.class", HighlightStyle::link("@type"));
    put("@lsp.type.enum", HighlightStyle::link("@type"));
    put("@lsp.type.interface", HighlightStyle::link("@type"));
    put("@lsp.type.struct", HighlightStyle::link("@type"));
    put("@lsp.type.typeParameter", HighlightStyle::fg(type_name));
    put(
        "@lsp.type.parameter",
        HighlightStyle::link("@variable.parameter"),
    );
    put("@lsp.type.variable", HighlightStyle::link("@variable"));
    put("@lsp.type.property", HighlightStyle::link("@property"));
    put("@lsp.type.enumMember", HighlightStyle::fg(constant));
    put("@lsp.type.function", HighlightStyle::link("@function"));
    put("@lsp.type.method", HighlightStyle::link("@function.method"));
    put("@lsp.type.macro", HighlightStyle::link("@function.macro"));
    put("@lsp.type.keyword", HighlightStyle::link("@keyword"));
    put("@lsp.type.comment", HighlightStyle::link("@comment"));
    put("@lsp.type.string", HighlightStyle::link("@string"));
    put("@lsp.type.number", HighlightStyle::link("@number"));
    put("@lsp.type.operator", HighlightStyle::link("@operator"));
    put("@lsp.type.attribute", HighlightStyle::link("@attribute"));
    put(
        "@lsp.type.lifetime",
        HighlightStyle::fg(lifetime).with_italic(true),
    );

    // Highest priority: explicit overrides
    for (group, style) in &spec.overrides {
        map.insert(group.clone(), style.clone());
    }

    let terminal_colors = match &p.terminal {
        Some(list) if !list.is_empty() => list.iter().map(|c| c.0.clone()).collect(),
        _ => vec![
            p.bg.0.clone(),
            p.red.0.clone(),
            p.green.0.clone(),
            p.yellow.0.clone(),
            p.blue.0.clone(),
            p.purple.0.clone(),
            p.cyan.0.clone(),
            p.fg.0.clone(),
            p.fg_muted.0.clone(),
            p.red.0.clone(),
            p.green.0.clone(),
            p.yellow.0.clone(),
            p.blue.0.clone(),
            p.purple.0.clone(),
            p.cyan.0.clone(),
            p.fg.0.clone(),
        ],
    };

    let highlights = map
        .into_iter()
        .map(|(group, style)| HighlightEntry { group, style })
        .collect();

    ResolvedTheme {
        name: spec.name.clone(),
        background: spec.background.as_str(),
        terminal_colors,
        highlights,
    }
}

/// Deserialize and validate a custom theme defined in TOML.
pub fn parse_theme_toml(raw: &str) -> Result<ThemeSpec, String> {
    let spec: ThemeSpec = toml::from_str(raw).map_err(|e| format!("invalid theme TOML: {e}"))?;
    if spec.name.trim().is_empty() {
        return Err("theme.name must not be empty".into());
    }
    spec.palette.validate()?;
    Ok(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_toml() -> &'static str {
        r##"
name = "sample"
background = "dark"

[palette]
bg = "#1e2229"
bg_alt = "#1e1d28"
bg_float = "#232629"
bg_line = "#2e3439"
bg_sel = "#186c60"
bg_search = "#1abc9c"
border = "#414244"
fg = "#fcfcfc"
fg_dim = "#adb4be"
fg_muted = "#9b9ea4"
comment = "#9b9ea4"
red = "#ed2b2a"
green = "#98d8aa"
yellow = "#f7d060"
blue = "#6acafc"
purple = "#a56cc1"
cyan = "#1abc9c"
orange = "#ffdd88"

[overrides.Comment]
italic = false
"##
    }

    #[test]
    fn parses_valid_toml_and_applies_overrides() -> Result<(), String> {
        let spec = parse_theme_toml(sample_toml())?;
        let resolved = resolve_theme(&spec);
        assert_eq!(resolved.name, "sample");
        assert_eq!(resolved.background, "dark");
        assert_eq!(resolved.terminal_colors.len(), 16);

        let comment = resolved
            .highlights
            .iter()
            .find(|h| h.group == "Comment")
            .ok_or("missing Comment group")?;
        assert_eq!(comment.style.italic, Some(false));
        Ok(())
    }

    #[test]
    fn rejects_invalid_hex_color() {
        let bad = sample_toml().replace("#1e2229", "not-a-color");
        assert!(parse_theme_toml(&bad).is_err());
    }
}
