//! Pure indentation guide calculation (zero `mlua` dependency).

/// A single indent guide mark to overlay on a 0-based buffer row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndentGuide {
    pub row: usize,
    pub byte_col: usize,
    pub win_col: usize,
    pub use_win_col: bool,
}

/// Compute leading visual column width of `line` (expanding tabs using `tabstop`).
pub fn leading_display_cols(line: &str, tabstop: usize) -> usize {
    let ts = tabstop.max(1);
    let mut col = 0usize;
    for byte in line.bytes() {
        match byte {
            b' ' => col += 1,
            b'\t' => col += ts - (col % ts),
            _ => break,
        }
    }
    col
}

/// Map a target visual column to a byte offset within leading ASCII whitespace, if present.
fn byte_col_for_display_col(line: &str, target_col: usize, tabstop: usize) -> Option<usize> {
    let ts = tabstop.max(1);
    let mut col = 0usize;
    for (idx, byte) in line.bytes().enumerate() {
        if col == target_col {
            return match byte {
                b' ' | b'\t' => Some(idx),
                _ => None,
            };
        }
        match byte {
            b' ' => col += 1,
            b'\t' => {
                col += ts - (col % ts);
                if col > target_col {
                    return None;
                }
            }
            _ => return None,
        }
    }
    None
}

/// Compute indent guide positions for `lines` (including continuous guides across blank lines).
pub fn compute_guides(lines: &[String], shiftwidth: usize, tabstop: usize) -> Vec<IndentGuide> {
    let step = shiftwidth.max(1);
    let ts = tabstop.max(1);
    let n = lines.len();
    if n == 0 {
        return Vec::new();
    }

    let mut is_blank = vec![false; n];
    let mut levels = vec![0usize; n];
    for (i, line) in lines.iter().enumerate() {
        if line.bytes().all(|b| b == b' ' || b == b'\t') {
            is_blank[i] = true;
        } else {
            levels[i] = leading_display_cols(line, ts) / step;
        }
    }

    // Two linear passes (no recursion) to carry indent level across blank lines.
    let mut prev_level = vec![0usize; n];
    let mut seen = 0usize;
    for i in 0..n {
        if is_blank[i] {
            prev_level[i] = seen;
        } else {
            seen = levels[i];
        }
    }
    let mut next_level = vec![0usize; n];
    let mut seen_back = 0usize;
    for i in (0..n).rev() {
        if is_blank[i] {
            next_level[i] = seen_back;
        } else {
            seen_back = levels[i];
        }
    }

    let mut guides = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let level = if is_blank[row] {
            prev_level[row].min(next_level[row])
        } else {
            levels[row]
        };
        for k in 0..level {
            let win_col = k * step;
            match byte_col_for_display_col(line, win_col, ts) {
                Some(byte_col) => guides.push(IndentGuide {
                    row,
                    byte_col,
                    win_col,
                    use_win_col: false,
                }),
                None if is_blank[row] => guides.push(IndentGuide {
                    row,
                    byte_col: 0,
                    win_col,
                    use_win_col: true,
                }),
                None => {}
            }
        }
    }
    guides
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_nested_guides_and_bridges_blank_lines() {
        let lines: Vec<String> = [
            "pub fn f() {",
            "    if true {",
            "        work();",
            "",
            "        more();",
            "    }",
            "}",
            "",
            "fn g() {}",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let guides = compute_guides(&lines, 4, 4);
        let for_row = |r: usize| -> Vec<usize> {
            guides
                .iter()
                .filter(|g| g.row == r)
                .map(|g| g.win_col)
                .collect()
        };

        assert_eq!(for_row(0), Vec::<usize>::new());
        assert_eq!(for_row(1), vec![0]);
        assert_eq!(for_row(2), vec![0, 4]);
        assert_eq!(for_row(3), vec![0, 4]); // blank line inside nested block
        assert!(guides.iter().filter(|g| g.row == 3).all(|g| g.use_win_col));
        assert_eq!(for_row(4), vec![0, 4]);
        assert_eq!(for_row(5), vec![0]);
        assert_eq!(for_row(6), Vec::<usize>::new());
        assert_eq!(for_row(7), Vec::<usize>::new()); // blank line between top-level fns
    }

    #[test]
    fn expands_tabs_for_indent_width() {
        assert_eq!(leading_display_cols("\t\tcode", 4), 8);
        assert_eq!(leading_display_cols("  \tcode", 4), 4);
    }
}
