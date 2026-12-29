//! Pure Rust LSP symbol tree model and iterative flattener (zero `mlua`).

/// Metadata for rendering an LSP `SymbolKind` numeric tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolKindMeta {
    pub icon: &'static str,
    pub hl_group: &'static str,
}

/// Map LSP `SymbolKind` (1..=26) to a compact Nerd Font/ASCII badge and highlight group.
pub const fn symbol_kind_meta(kind: i64) -> SymbolKindMeta {
    match kind {
        1 => SymbolKindMeta {
            icon: "F",
            hl_group: "Title",
        },
        2 | 3 | 4 => SymbolKindMeta {
            icon: "M",
            hl_group: "Include",
        },
        5 | 23 => SymbolKindMeta {
            icon: "S",
            hl_group: "Type",
        },
        6 | 9 | 12 => SymbolKindMeta {
            icon: "f",
            hl_group: "Function",
        },
        7 | 8 | 13 => SymbolKindMeta {
            icon: "v",
            hl_group: "Identifier",
        },
        10 => SymbolKindMeta {
            icon: "E",
            hl_group: "Type",
        },
        11 => SymbolKindMeta {
            icon: "I",
            hl_group: "Type",
        },
        14 => SymbolKindMeta {
            icon: "c",
            hl_group: "Constant",
        },
        22 => SymbolKindMeta {
            icon: "e",
            hl_group: "Constant",
        },
        _ => SymbolKindMeta {
            icon: "•",
            hl_group: "Comment",
        },
    }
}

/// Hierarchical LSP symbol node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolNode {
    pub name: String,
    pub detail: String,
    pub kind: i64,
    pub line: usize,
    pub col: usize,
    pub children: Vec<SymbolNode>,
}

/// Flattened symbol row ready for sidebar display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatSymbol {
    pub name: String,
    pub detail: String,
    pub kind: i64,
    pub line: usize,
    pub col: usize,
    pub depth: usize,
}

/// Flatten a forest of [`SymbolNode`] into display order using an explicit stack (no recursion).
pub fn flatten_symbols(roots: &[SymbolNode]) -> Vec<FlatSymbol> {
    let mut out = Vec::new();
    let mut stack: Vec<(&SymbolNode, usize)> = Vec::new();
    for node in roots.iter().rev() {
        stack.push((node, 0));
    }
    while let Some((node, depth)) = stack.pop() {
        out.push(FlatSymbol {
            name: node.name.clone(),
            detail: node.detail.clone(),
            kind: node.kind,
            line: node.line,
            col: node.col,
            depth,
        });
        for child in node.children.iter().rev() {
            stack.push((child, depth + 1));
        }
    }
    out
}

/// Find the deepest/latest symbol whose starting line is `<= cur_line` (1-based).
pub fn find_active_index(flat: &[FlatSymbol], cur_line: usize) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (idx, sym) in flat.iter().enumerate() {
        if sym.line <= cur_line {
            best = Some(idx);
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flattens_nested_symbols_iteratively() {
        let roots = vec![SymbolNode {
            name: "App".into(),
            detail: "struct".into(),
            kind: 23,
            line: 10,
            col: 0,
            children: vec![
                SymbolNode {
                    name: "new".into(),
                    detail: "fn".into(),
                    kind: 6,
                    line: 12,
                    col: 4,
                    children: Vec::new(),
                },
                SymbolNode {
                    name: "run".into(),
                    detail: "fn".into(),
                    kind: 6,
                    line: 20,
                    col: 4,
                    children: Vec::new(),
                },
            ],
        }];

        let flat = flatten_symbols(&roots);
        assert_eq!(flat.len(), 3);
        assert_eq!(flat[0].name, "App");
        assert_eq!(flat[0].depth, 0);
        assert_eq!(flat[1].name, "new");
        assert_eq!(flat[1].depth, 1);
        assert_eq!(flat[2].name, "run");
        assert_eq!(flat[2].depth, 1);

        assert_eq!(find_active_index(&flat, 9), None);
        assert_eq!(find_active_index(&flat, 10), Some(0));
        assert_eq!(find_active_index(&flat, 15), Some(1));
        assert_eq!(find_active_index(&flat, 30), Some(2));
    }
}
