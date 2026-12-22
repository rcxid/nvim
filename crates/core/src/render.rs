//! Declarative styled lines and byte-accurate highlight spans (zero `mlua` dependency).

/// A single byte-level highlight range on a rendered line (0-based `[col_start, col_end)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub row: usize,
    pub col_start: usize,
    pub col_end: usize,
    pub group: String,
}

/// A text fragment paired with an optional Neovim highlight group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub hl: Option<&'static str>,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            hl: None,
        }
    }

    pub fn styled(text: impl Into<String>, group: &'static str) -> Self {
        Self {
            text: text.into(),
            hl: Some(group),
        }
    }
}

/// A single declarative line built sequentially from [`Span`] segments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyledLine {
    spans: Vec<Span>,
}

impl StyledLine {
    pub fn empty() -> Self {
        Self { spans: Vec::new() }
    }

    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            spans: vec![Span::plain(text)],
        }
    }

    pub fn styled(text: impl Into<String>, group: &'static str) -> Self {
        Self {
            spans: vec![Span::styled(text, group)],
        }
    }

    pub fn push(mut self, span: Span) -> Self {
        self.spans.push(span);
        self
    }

    pub fn push_plain(self, text: impl Into<String>) -> Self {
        self.push(Span::plain(text))
    }

    pub fn push_styled(self, text: impl Into<String>, group: &'static str) -> Self {
        self.push(Span::styled(text, group))
    }

    pub fn spans(&self) -> &[Span] {
        &self.spans
    }
}

/// Compiled lines and exact byte-offset highlight spans ready for Neovim buffer rendering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderedLines {
    pub lines: Vec<String>,
    pub highlights: Vec<HighlightSpan>,
}

/// Compile declarative [`StyledLine`] items into plain lines plus 0-based byte highlight spans.
/// Empty styled spans are skipped so Neovim never receives zero-width/out-of-range extmarks.
pub fn render_lines(styled: &[StyledLine]) -> RenderedLines {
    let mut lines = Vec::with_capacity(styled.len());
    let mut highlights = Vec::new();

    for (row, line) in styled.iter().enumerate() {
        let mut buf = String::new();
        for span in &line.spans {
            let col_start = buf.len();
            buf.push_str(&span.text);
            let col_end = buf.len();
            if let Some(group) = span.hl {
                if col_end > col_start {
                    highlights.push(HighlightSpan {
                        row,
                        col_start,
                        col_end,
                        group: group.to_string(),
                    });
                }
            }
        }
        lines.push(buf);
    }

    RenderedLines { lines, highlights }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_plain_and_empty_lines_without_highlights() {
        let rendered = render_lines(&[StyledLine::empty(), StyledLine::plain("hello")]);
        assert_eq!(rendered.lines, vec!["", "hello"]);
        assert!(rendered.highlights.is_empty());
    }

    #[test]
    fn computes_exact_utf8_byte_offsets() {
        let rendered = render_lines(&[
            StyledLine::styled("▾ 文件标题", "Title"),
            StyledLine::plain("  ")
                .push(Span::styled("*", "DiagnosticWarn"))
                .push_plain(" 配置项 ")
                .push_styled("已启用", "String"),
        ]);

        assert_eq!(rendered.lines, vec!["▾ 文件标题", "  * 配置项 已启用"]);
        assert_eq!(
            rendered.highlights,
            vec![
                HighlightSpan {
                    row: 0,
                    col_start: 0,
                    col_end: "▾ 文件标题".len(),
                    group: "Title".into(),
                },
                HighlightSpan {
                    row: 1,
                    col_start: 2,
                    col_end: 3,
                    group: "DiagnosticWarn".into(),
                },
                HighlightSpan {
                    row: 1,
                    col_start: "  * 配置项 ".len(),
                    col_end: "  * 配置项 已启用".len(),
                    group: "String".into(),
                },
            ]
        );
    }

    #[test]
    fn skips_empty_styled_spans() {
        let rendered =
            render_lines(&[StyledLine::styled("", "Comment").push_styled("ok", "Title")]);
        assert_eq!(rendered.lines, vec!["ok"]);
        assert_eq!(
            rendered.highlights,
            vec![HighlightSpan {
                row: 0,
                col_start: 0,
                col_end: 2,
                group: "Title".into(),
            }]
        );
    }
}
