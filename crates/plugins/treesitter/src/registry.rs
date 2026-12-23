//! Curated built-in registry of official Tree-sitter parser repositories.

/// Static descriptor for an installable Tree-sitter language parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParserSpec {
    pub lang: &'static str,
    pub repo: &'static str,
    pub src_dir: &'static str,
    pub queries_dir: &'static str,
    pub has_scanner: bool,
}

/// Curated first-party language list (matches `docs/TREESITTER.md`).
pub const PARSERS: &[ParserSpec] = &[
    ParserSpec {
        lang: "rust",
        repo: "https://github.com/tree-sitter/tree-sitter-rust",
        src_dir: "src",
        queries_dir: "queries",
        has_scanner: true,
    },
    ParserSpec {
        lang: "toml",
        repo: "https://github.com/tree-sitter-grammars/tree-sitter-toml",
        src_dir: "src",
        queries_dir: "queries",
        has_scanner: true,
    },
    ParserSpec {
        lang: "json",
        repo: "https://github.com/tree-sitter/tree-sitter-json",
        src_dir: "src",
        queries_dir: "queries",
        has_scanner: false,
    },
    ParserSpec {
        lang: "bash",
        repo: "https://github.com/tree-sitter/tree-sitter-bash",
        src_dir: "src",
        queries_dir: "queries",
        has_scanner: true,
    },
    ParserSpec {
        lang: "yaml",
        repo: "https://github.com/tree-sitter-grammars/tree-sitter-yaml",
        src_dir: "src",
        queries_dir: "queries",
        has_scanner: true,
    },
    ParserSpec {
        lang: "python",
        repo: "https://github.com/tree-sitter/tree-sitter-python",
        src_dir: "src",
        queries_dir: "queries",
        has_scanner: true,
    },
    ParserSpec {
        lang: "go",
        repo: "https://github.com/tree-sitter/tree-sitter-go",
        src_dir: "src",
        queries_dir: "queries",
        has_scanner: false,
    },
    ParserSpec {
        lang: "javascript",
        repo: "https://github.com/tree-sitter/tree-sitter-javascript",
        src_dir: "src",
        queries_dir: "queries",
        has_scanner: true,
    },
    ParserSpec {
        lang: "typescript",
        repo: "https://github.com/tree-sitter/tree-sitter-typescript",
        src_dir: "typescript/src",
        queries_dir: "queries",
        has_scanner: true,
    },
];

/// Look up a curated parser specification by language name.
pub fn find_parser(lang: &str) -> Option<&'static ParserSpec> {
    PARSERS.iter().find(|spec| spec.lang == lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_parser_returns_expected_rust_spec() {
        let Some(spec) = find_parser("rust") else {
            panic!("rust parser missing from registry");
        };
        assert!(spec.has_scanner);
        assert_eq!(spec.src_dir, "src");
        assert!(find_parser("nonexistent_lang").is_none());
    }
}
