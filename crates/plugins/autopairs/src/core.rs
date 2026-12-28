//! Pure-Rust delimiter pairing rules for `autopairs` (zero `mlua`).

/// Characters immediately before and after the insert-mode cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairNeighbors {
    pub prev: Option<char>,
    pub next: Option<char>,
}

/// Return the matching closing delimiter for `open`.
pub fn matching_close(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        '`' => Some('`'),
        _ => None,
    }
}

/// Return `true` when `(left, right)` form a supported bracket or quote pair.
pub fn is_pair(left: char, right: char) -> bool {
    matching_close(left) == Some(right)
}

/// Return `true` when `(left, right)` form an expandable bracket pair (`()`, `[]`, `{}`).
pub fn is_bracket_pair(left: char, right: char) -> bool {
    matches!((left, right), ('(', ')') | ('[', ']') | ('{', '}'))
}

fn is_quote(ch: char) -> bool {
    matches!(ch, '"' | '\'' | '`')
}

/// Extract the characters directly before and after byte column `col_bytes`.
pub fn char_before_and_after(line: &str, col_bytes: usize) -> PairNeighbors {
    let clamped = col_bytes.min(line.len());
    let mut split = clamped;
    while split > 0 && !line.is_char_boundary(split) {
        split -= 1;
    }
    let prev = line[..split].chars().next_back();
    let next = line[split..].chars().next();
    PairNeighbors { prev, next }
}

/// Decide whether typing `open` should step over `next` (only relevant for quotes).
pub fn should_step_over_quote(open: char, next: Option<char>) -> bool {
    is_quote(open) && next == Some(open)
}

/// Decide whether typing `open` should auto-insert its closing delimiter.
pub fn should_auto_close(open: char, neighbors: PairNeighbors, filetype: &str) -> bool {
    if matching_close(open).is_none() {
        return false;
    }
    // Avoid pairing right after a backslash escape.
    if neighbors.prev == Some('\\') {
        return false;
    }
    if is_quote(open) {
        if neighbors.next == Some(open) {
            return false;
        }
        // Avoid turning Rust lifetimes (`'a`, `&'static`, `<'a>`) or contractions (`don't`) into pairs.
        if open == '\'' {
            if let Some(p) = neighbors.prev {
                if p.is_alphanumeric() || p == '_' {
                    return false;
                }
                if filetype == "rust" && matches!(p, '&' | '<' | ',' | '(' | ' ') {
                    return false;
                }
            }
        }
        return true;
    }
    // For brackets, avoid auto-pairing immediately before an identifier character.
    !neighbors
        .next
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// Decide whether typing closing bracket `close` should jump over `next`.
pub fn should_skip_close(close: char, next: Option<char>) -> bool {
    matches!(close, ')' | ']' | '}') && next == Some(close)
}

/// Decide whether pressing `<BS>` between `neighbors` should remove both characters.
pub fn should_delete_pair(neighbors: PairNeighbors) -> bool {
    match (neighbors.prev, neighbors.next) {
        (Some(l), Some(r)) => is_pair(l, r),
        _ => false,
    }
}

/// Decide whether pressing `<CR>` between `neighbors` should expand into 3 indented lines.
pub fn should_expand_cr(neighbors: PairNeighbors) -> bool {
    match (neighbors.prev, neighbors.next) {
        (Some(l), Some(r)) => is_bracket_pair(l, r),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_before_and_after_handles_utf8_and_bounds() {
        let line = "fn f(你好)";
        assert_eq!(
            char_before_and_after(line, 5),
            PairNeighbors {
                prev: Some('('),
                next: Some('你'),
            }
        );
        assert_eq!(
            char_before_and_after(line, 999),
            PairNeighbors {
                prev: Some(')'),
                next: None,
            }
        );
    }

    #[test]
    fn rust_lifetimes_and_escapes_do_not_autopair() {
        let lt = PairNeighbors {
            prev: Some('&'),
            next: None,
        };
        assert!(!should_auto_close('\'', lt, "rust"));
        assert!(should_auto_close('\'', lt, "lua"));

        let escaped = PairNeighbors {
            prev: Some('\\'),
            next: None,
        };
        assert!(!should_auto_close('"', escaped, "rust"));
    }

    #[test]
    fn brackets_skip_close_and_expand_cr() {
        let empty = PairNeighbors {
            prev: Some('{'),
            next: Some('}'),
        };
        assert!(should_delete_pair(empty));
        assert!(should_expand_cr(empty));
        assert!(should_skip_close('}', Some('}')));
        assert!(!should_auto_close(
            '(',
            PairNeighbors {
                prev: None,
                next: Some('a'),
            },
            "rust"
        ));
    }
}
