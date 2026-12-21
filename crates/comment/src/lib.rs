//! Line-comment toggle logic using Neovim's `commentstring`.

/// Parsed prefix and suffix around `%s` in a `commentstring`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommentSpec<'a> {
    prefix: &'a str,
    suffix: &'a str,
}

impl<'a> CommentSpec<'a> {
    fn parse(commentstring: &'a str) -> Option<Self> {
        let (raw_prefix, raw_suffix) = commentstring.split_once("%s")?;
        let prefix = raw_prefix.trim_end();
        let suffix = raw_suffix.trim_start();
        if prefix.is_empty() {
            return None;
        }
        Some(Self { prefix, suffix })
    }

    fn is_commented(&self, trimmed: &str) -> bool {
        if !trimmed.starts_with(self.prefix) {
            return false;
        }
        if self.suffix.is_empty() {
            true
        } else {
            trimmed.len() >= self.prefix.len() + self.suffix.len()
                && trimmed.ends_with(self.suffix)
        }
    }

    fn comment_line(&self, line: &str, indent_bytes: usize) -> String {
        let (indent, rest) = line.split_at(indent_bytes);
        if self.suffix.is_empty() {
            format!("{}{} {}", indent, self.prefix, rest)
        } else {
            format!("{}{} {} {}", indent, self.prefix, rest, self.suffix)
        }
    }

    fn uncomment_line(&self, line: &str) -> String {
        let indent_bytes = leading_whitespace_bytes(line);
        let (indent, rest) = line.split_at(indent_bytes);
        if !self.is_commented(rest) {
            return line.to_string();
        }

        let after_prefix = &rest[self.prefix.len()..];
        let after_prefix = after_prefix.strip_prefix(' ').unwrap_or(after_prefix);

        let inner = if self.suffix.is_empty() {
            after_prefix
        } else {
            let before_suffix = &after_prefix[..after_prefix.len() - self.suffix.len()];
            before_suffix.strip_suffix(' ').unwrap_or(before_suffix)
        };

        format!("{indent}{inner}")
    }
}

fn leading_whitespace_bytes(s: &str) -> usize {
    s.bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count()
}

/// Toggle line comments for `lines` according to Neovim's `commentstring`.
///
/// - If every non-blank line is already commented, uncomments them.
/// - Otherwise comments every non-blank line at the minimum shared indentation.
/// - Blank / whitespace-only lines are left unchanged.
/// - If `commentstring` is empty or does not contain `%s`, lines are returned unchanged.
pub fn toggle_lines(lines: &[String], commentstring: &str) -> Vec<String> {
    let Some(spec) = CommentSpec::parse(commentstring) else {
        return lines.to_vec();
    };

    let non_blank: Vec<&str> = lines
        .iter()
        .map(String::as_str)
        .filter(|l| !l.trim().is_empty())
        .collect();

    if non_blank.is_empty() {
        return lines.to_vec();
    }

    let all_commented = non_blank
        .iter()
        .all(|l| spec.is_commented(&l[leading_whitespace_bytes(l)..]));

    if all_commented {
        lines
            .iter()
            .map(|l| {
                if l.trim().is_empty() {
                    l.clone()
                } else {
                    spec.uncomment_line(l)
                }
            })
            .collect()
    } else {
        let min_indent = non_blank
            .iter()
            .map(|l| leading_whitespace_bytes(l))
            .min()
            .unwrap_or(0);

        lines
            .iter()
            .map(|l| {
                if l.trim().is_empty() {
                    l.clone()
                } else {
                    spec.comment_line(l, min_indent)
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    #[test]
    fn toggle_single_line_prefix_comment() {
        let input = s(&["local x = 1"]);
        let commented = toggle_lines(&input, "-- %s");
        assert_eq!(commented, s(&["-- local x = 1"]));
        let uncommented = toggle_lines(&commented, "-- %s");
        assert_eq!(uncommented, input);
    }

    #[test]
    fn toggle_multiline_preserves_min_indent_and_blank_lines() {
        let input = s(&["    if true then", "        return 1", "", "    end"]);
        let commented = toggle_lines(&input, "-- %s");
        assert_eq!(
            commented,
            s(&[
                "    -- if true then",
                "    --     return 1",
                "",
                "    -- end",
            ])
        );
        let uncommented = toggle_lines(&commented, "-- %s");
        assert_eq!(uncommented, input);
    }

    #[test]
    fn toggle_mixed_comments_all_first() {
        let input = s(&["// a", "b"]);
        let result = toggle_lines(&input, "// %s");
        assert_eq!(result, s(&["// // a", "// b"]));
    }

    #[test]
    fn toggle_wrapped_commentstring() {
        let input = s(&["  color: red;"]);
        let commented = toggle_lines(&input, "/* %s */");
        assert_eq!(commented, s(&["  /* color: red; */"]));
        let uncommented = toggle_lines(&commented, "/* %s */");
        assert_eq!(uncommented, input);
    }

    #[test]
    fn invalid_commentstring_is_noop() {
        let input = s(&["hello"]);
        assert_eq!(toggle_lines(&input, ""), input);
        assert_eq!(toggle_lines(&input, "# no placeholder"), input);
    }
}
