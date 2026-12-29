//! Strongly-typed built-in colorschemes (`killer_queen` and `nvim_core`).

use std::collections::BTreeMap;

use nvim_core_types::theme::{Background, Color, HighlightStyle, Palette, ThemeSpec};

/// Built-in `killer_queen` colorscheme (ported from `askfiy/killer-queen`).
pub fn killer_queen() -> ThemeSpec {
    let mut overrides = BTreeMap::new();
    overrides.insert(
        "MatchParen".into(),
        HighlightStyle::fg_bg(&Color::new("#1E2229"), &Color::new("#1ABC9C")).with_bold(true),
    );
    overrides.insert(
        "PmenuSel".into(),
        HighlightStyle::fg_bg(&Color::new("#1E2229"), &Color::new("#1ABC9C")).with_bold(true),
    );
    overrides.insert(
        "DiagnosticInfo".into(),
        HighlightStyle::fg(&Color::new("#1ABC9C")),
    );
    overrides.insert(
        "DiagnosticHint".into(),
        HighlightStyle::fg(&Color::new("#6ACAFC")),
    );
    overrides.insert(
        "DiagnosticUnderlineInfo".into(),
        HighlightStyle::default().with_undercurl(&Color::new("#1ABC9C")),
    );
    overrides.insert(
        "DiagnosticUnderlineInformation".into(),
        HighlightStyle::default().with_undercurl(&Color::new("#1ABC9C")),
    );
    overrides.insert(
        "DiagnosticUnderlineHint".into(),
        HighlightStyle::default().with_undercurl(&Color::new("#6ACAFC")),
    );
    overrides.insert(
        "@punctuation.special".into(),
        HighlightStyle::fg(&Color::new("#F2AFEF")),
    );
    overrides.insert(
        "Todo".into(),
        HighlightStyle::fg(&Color::new("#96FFFF")).with_bold(true),
    );

    ThemeSpec {
        name: "killer_queen".into(),
        background: Background::Dark,
        italic_comments: true,
        bold_keywords: false,
        palette: Palette {
            bg: Color::new("#1E2229"),
            bg_alt: Color::new("#1E1D28"),
            bg_float: Color::new("#232629"),
            bg_line: Color::new("#2E3439"),
            bg_sel: Color::new("#186C60"),
            bg_search: Color::new("#1ABC9C"),
            border: Color::new("#414244"),
            fg: Color::new("#FCFCFC"),
            fg_dim: Color::new("#9B9EA4"),
            fg_muted: Color::new("#9B9EA4"),
            comment: Color::new("#9B9EA4"),
            red: Color::new("#ED2B2A"),
            green: Color::new("#98D8AA"),
            yellow: Color::new("#F7D060"),
            blue: Color::new("#6ACAFC"),
            purple: Color::new("#A56CC1"),
            cyan: Color::new("#1ABC9C"),
            orange: Color::new("#FFDD88"),
            accent: Some(Color::new("#1ABC9C")),
            float_border: Some(Color::new("#9B9EA4")),
            statusline_fg: None,
            statusline_bg: None,
            tabline_bg: Some(Color::new("#232629")),
            search_fg: None,
            diff_add_bg: Some(Color::new("#21382c")),
            diff_change_bg: Some(Color::new("#414244")),
            diff_delete_bg: None,
            diff_text_bg: None,
            indent_line: Some(Color::new("#333A42")),
            keyword: Some(Color::new("#E95793")),
            string: Some(Color::new("#AAEDC1")),
            constant: Some(Color::new("#FFDD88")),
            identifier: Some(Color::new("#96FFFF")),
            func: Some(Color::new("#77D8D8")),
            func_call: Some(Color::new("#96FFFF")),
            func_builtin: Some(Color::new("#96FFFF")),
            type_name: Some(Color::new("#96FFFF")),
            special: Some(Color::new("#77D8D8")),
            delimiter: Some(Color::new("#F2AFEF")),
            bracket: Some(Color::new("#FFFFFF")),
            attribute: Some(Color::new("#F2AFEF")),
            operator: Some(Color::new("#FFFFFF")),
            variable: Some(Color::new("#FFFFFF")),
            var_builtin: Some(Color::new("#96FFFF")),
            member: Some(Color::new("#FFFFFF")),
            module: Some(Color::new("#F2AFEF")),
            label: Some(Color::new("#FFDD88")),
            preproc: Some(Color::new("#E95793")),
            macro_call: Some(Color::new("#E95793")),
            tag: Some(Color::new("#77D8D8")),
            tag_attr: Some(Color::new("#F2AFEF")),
            url: Some(Color::new("#FFDD88")),
            lifetime: Some(Color::new("#FFDD88")),
            terminal: Some(vec![
                Color::new("#1E2229"),
                Color::new("#ED2B2A"),
                Color::new("#98D8AA"),
                Color::new("#F7D060"),
                Color::new("#6ACAFC"),
                Color::new("#A56CC1"),
                Color::new("#1ABC9C"),
                Color::new("#FCFCFC"),
                Color::new("#9B9EA4"),
                Color::new("#E95793"),
                Color::new("#AAEDC1"),
                Color::new("#FFDD88"),
                Color::new("#96FFFF"),
                Color::new("#F2AFEF"),
                Color::new("#77D8D8"),
                Color::new("#FFFFFF"),
            ]),
        },
        overrides,
    }
}

/// Built-in `nvim_core` colorscheme (Zed One Dark-inspired).
pub fn nvim_core() -> ThemeSpec {
    let mut overrides = BTreeMap::new();
    overrides.insert(
        "Search".into(),
        HighlightStyle::fg_bg(&Color::new("#1e2127"), &Color::new("#e5c07b")),
    );
    overrides.insert(
        "MatchParen".into(),
        HighlightStyle::fg_bg(&Color::new("#73ade9"), &Color::new("#3e4452")).with_bold(true),
    );
    overrides.insert(
        "PmenuSel".into(),
        HighlightStyle::fg_bg(&Color::new("#dce0e5"), &Color::new("#2f3542")).with_bold(true),
    );
    overrides.insert(
        "Directory".into(),
        HighlightStyle::fg(&Color::new("#73ade9")),
    );
    overrides.insert(
        "Title".into(),
        HighlightStyle::fg(&Color::new("#73ade9")).with_bold(true),
    );

    ThemeSpec {
        name: "nvim_core".into(),
        background: Background::Dark,
        italic_comments: true,
        bold_keywords: false,
        palette: Palette {
            bg: Color::new("#1e2127"),
            bg_alt: Color::new("#181a1f"),
            bg_float: Color::new("#21252b"),
            bg_line: Color::new("#242830"),
            bg_sel: Color::new("#2f3542"),
            bg_search: Color::new("#3e4452"),
            border: Color::new("#3b4048"),
            fg: Color::new("#dce0e5"),
            fg_dim: Color::new("#adb4be"),
            fg_muted: Color::new("#636a76"),
            comment: Color::new("#5d636f"),
            red: Color::new("#e06c75"),
            green: Color::new("#a1c181"),
            yellow: Color::new("#e5c07b"),
            blue: Color::new("#73ade9"),
            purple: Color::new("#c678dd"),
            cyan: Color::new("#56b6c2"),
            orange: Color::new("#d19a66"),
            accent: Some(Color::new("#73ade9")),
            float_border: None,
            statusline_fg: None,
            statusline_bg: None,
            tabline_bg: None,
            search_fg: None,
            diff_add_bg: Some(Color::new("#243026")),
            diff_change_bg: Some(Color::new("#302c22")),
            diff_delete_bg: Some(Color::new("#332224")),
            diff_text_bg: Some(Color::new("#3d3728")),
            indent_line: None,
            keyword: None,
            string: None,
            constant: None,
            identifier: Some(Color::new("#e06c75")),
            func: None,
            func_call: None,
            func_builtin: None,
            type_name: None,
            special: None,
            delimiter: None,
            bracket: None,
            attribute: None,
            operator: None,
            variable: None,
            var_builtin: Some(Color::new("#e06c75")),
            member: Some(Color::new("#e06c75")),
            module: None,
            label: Some(Color::new("#e06c75")),
            preproc: None,
            macro_call: None,
            tag: None,
            tag_attr: None,
            url: None,
            lifetime: None,
            terminal: None,
        },
        overrides,
    }
}

/// Built-in `jetbrains_dark` colorscheme (ported from `artemevsevev/zed-theme-jetbrains`).
pub fn jetbrains_dark() -> ThemeSpec {
    let mut overrides = BTreeMap::new();
    overrides.insert(
        "CursorLineNr".into(),
        HighlightStyle::fg(&Color::new("#a1a3ab")).with_bold(true),
    );
    overrides.insert(
        "Search".into(),
        HighlightStyle::fg_bg(&Color::new("#dfe1e5"), &Color::new("#2d543f")),
    );
    overrides.insert(
        "MatchParen".into(),
        HighlightStyle::fg_bg(&Color::new("#dfe1e5"), &Color::new("#373b39")).with_bold(true),
    );
    overrides.insert(
        "PmenuSel".into(),
        HighlightStyle::fg_bg(&Color::new("#dfe1e5"), &Color::new("#43454a")).with_bold(true),
    );
    overrides.insert(
        "@type.builtin".into(),
        HighlightStyle::fg(&Color::new("#cf8e6d")),
    );
    overrides.insert(
        "@lsp.type.interface".into(),
        HighlightStyle::fg(&Color::new("#8d91dc")),
    );
    overrides.insert(
        "@lsp.type.enum".into(),
        HighlightStyle::fg(&Color::new("#a6bb77")).with_italic(true),
    );
    overrides.insert(
        "@lsp.type.enumMember".into(),
        HighlightStyle::fg(&Color::new("#8cc8d4")).with_italic(true),
    );
    overrides.insert(
        "@lsp.type.typeParameter".into(),
        HighlightStyle::fg(&Color::new("#3cacac")),
    );
    overrides.insert(
        "@punctuation.special".into(),
        HighlightStyle::fg(&Color::new("#b3ae60")),
    );
    overrides.insert(
        "@property".into(),
        HighlightStyle::fg(&Color::new("#c77dbb")),
    );
    overrides.insert(
        "@variable.member".into(),
        HighlightStyle::fg(&Color::new("#c77dbb")),
    );

    ThemeSpec {
        name: "jetbrains_dark".into(),
        background: Background::Dark,
        italic_comments: true,
        bold_keywords: false,
        palette: Palette {
            bg: Color::new("#1e1f22"),
            bg_alt: Color::new("#26282b"),
            bg_float: Color::new("#26282b"),
            bg_line: Color::new("#26282e"),
            bg_sel: Color::new("#214283"),
            bg_search: Color::new("#2d543f"),
            border: Color::new("#393b41"),
            fg: Color::new("#bcbec4"),
            fg_dim: Color::new("#b0b1b3"),
            fg_muted: Color::new("#4b5059"),
            comment: Color::new("#727782"),
            red: Color::new("#f27481"),
            green: Color::new("#6aab73"),
            yellow: Color::new("#d5b778"),
            blue: Color::new("#56a8f5"),
            purple: Color::new("#c77dbb"),
            cyan: Color::new("#2aacb8"),
            orange: Color::new("#cf8e6d"),
            accent: Some(Color::new("#3474f0")),
            float_border: Some(Color::new("#393b41")),
            statusline_fg: Some(Color::new("#dfe1e5")),
            statusline_bg: Some(Color::new("#26282b")),
            tabline_bg: Some(Color::new("#26282b")),
            search_fg: Some(Color::new("#dfe1e5")),
            diff_add_bg: Some(Color::new("#294436")),
            diff_change_bg: Some(Color::new("#373b39")),
            diff_delete_bg: Some(Color::new("#45302b")),
            diff_text_bg: Some(Color::new("#2d543f")),
            indent_line: Some(Color::new("#393b40")),
            keyword: Some(Color::new("#cf8e6d")),
            string: Some(Color::new("#6aab73")),
            constant: Some(Color::new("#2aacb8")),
            identifier: Some(Color::new("#bcbec4")),
            func: Some(Color::new("#56a8f5")),
            func_call: Some(Color::new("#56a8f5")),
            func_builtin: Some(Color::new("#56a8f5")),
            type_name: Some(Color::new("#a6bb77")),
            special: Some(Color::new("#56a8f5")),
            delimiter: Some(Color::new("#bcbec4")),
            bracket: Some(Color::new("#bcbec4")),
            attribute: Some(Color::new("#b3ae60")),
            operator: Some(Color::new("#bcbec4")),
            variable: Some(Color::new("#bcbec4")),
            var_builtin: Some(Color::new("#e59eae")),
            member: Some(Color::new("#c77dbb")),
            module: Some(Color::new("#bcbec4")),
            label: Some(Color::new("#d5b778")),
            preproc: Some(Color::new("#cf8e6d")),
            macro_call: Some(Color::new("#b3ae60")),
            tag: Some(Color::new("#d5b778")),
            tag_attr: Some(Color::new("#bcbec4")),
            url: Some(Color::new("#548af7")),
            lifetime: Some(Color::new("#20999d")),
            terminal: Some(vec![
                Color::new("#878787"),
                Color::new("#f27481"),
                Color::new("#6bcc62"),
                Color::new("#e0ce70"),
                Color::new("#5594fa"),
                Color::new("#c092fa"),
                Color::new("#47ccbd"),
                Color::new("#ced0d6"),
                Color::new("#8c8e93"),
                Color::new("#ff6b7a"),
                Color::new("#67ff59"),
                Color::new("#ffec1a"),
                Color::new("#3399ff"),
                Color::new("#d970ff"),
                Color::new("#40ffe9"),
                Color::new("#ffffff"),
            ]),
        },
        overrides,
    }
}

/// All built-in colorschemes bundled with `nvim_core`.
pub fn builtin_themes() -> Vec<ThemeSpec> {
    vec![killer_queen(), nvim_core(), jetbrains_dark()]
}

/// Look up a built-in theme by name.
pub fn find_builtin(name: &str) -> Option<ThemeSpec> {
    builtin_themes().into_iter().find(|t| t.name == name)
}
