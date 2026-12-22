//! Pure Rust declarative layout engine (zero `mlua` dependency, iterative traversal).
//!
//! Supports nested horizontal (left/right) and vertical (top/bottom) splits with
//! `Fixed`, `Percent`, and `Fill` sizing.

use std::collections::HashMap;

/// Screen-relative floating window rectangle (0-based `row`/`col`, positive `width`/`height`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinRect {
    pub row: i64,
    pub col: i64,
    pub width: i64,
    pub height: i64,
}

impl WinRect {
    /// Create a centered rectangle inside a `(screen_w, screen_h)` editor viewport.
    /// Non-finite or out-of-range ratios are safely clamped to `0.1..=1.0`.
    pub fn centered(screen_w: i64, screen_h: i64, width_ratio: f64, height_ratio: f64) -> Self {
        let sw = screen_w.max(1);
        let sh = screen_h.max(1);
        let wr = normalize_ratio(width_ratio, 0.8);
        let hr = normalize_ratio(height_ratio, 0.7);
        // safe: ratios are finite in `0.1..=1.0` and viewport dimensions fit well within i64/f64.
        let width = ((sw as f64 * wr).floor() as i64).clamp(1, sw);
        // safe: same as above.
        let height = ((sh as f64 * hr).floor() as i64).clamp(1, sh);
        let row = ((sh - height) / 2).max(0);
        let col = ((sw - width) / 2).max(0);
        Self {
            row,
            col,
            width,
            height,
        }
    }
}

/// Split axis for a [`Layout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Arrange children left-to-right.
    Horizontal,
    /// Arrange children top-to-bottom.
    Vertical,
}

/// Sizing rule along the parent [`Layout`]'s split axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
    /// Fixed number of columns (horizontal) or rows (vertical).
    Fixed(i64),
    /// Fraction of available axis space (clamped to `0.0..=1.0`; non-finite becomes `0.0`).
    Percent(f64),
    /// Equally share any remaining axis space after `Fixed` and `Percent` children.
    Fill,
}

/// Child element inside a [`Layout`].
#[derive(Debug, Clone)]
pub enum LayoutNode {
    Pane { id: &'static str },
    Split(Layout),
}

/// A sized child entry inside a [`Layout`].
#[derive(Debug, Clone)]
pub struct LayoutChild {
    pub size: Size,
    pub node: LayoutNode,
}

/// Declarative split layout tree evaluated iteratively (no recursion).
#[derive(Debug, Clone)]
pub struct Layout {
    pub dir: Direction,
    pub gap: i64,
    pub children: Vec<LayoutChild>,
}

fn normalize_ratio(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.1, 1.0)
    } else {
        fallback
    }
}

fn normalize_percent(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn allocate_spans(total: i64, gap: i64, children: &[LayoutChild]) -> Vec<i64> {
    let count = children.len();
    if count == 0 {
        return Vec::new();
    }

    let safe_gap = gap.max(0);
    // safe: layout child count is always small and fits well within i64.
    let total_gap = safe_gap.saturating_mul((count - 1) as i64);
    let available = total.saturating_sub(total_gap).max(0);

    let mut spans = vec![0i64; count];
    let mut used = 0i64;
    let mut fill_count = 0i64;

    for (idx, child) in children.iter().enumerate() {
        let span = match child.size {
            Size::Fixed(n) => n.max(0),
            Size::Percent(p) => {
                // safe: `normalize_percent` guarantees finite `0.0..=1.0`.
                ((available as f64) * normalize_percent(p)).floor() as i64
            }
            Size::Fill => {
                fill_count += 1;
                continue;
            }
        };
        let clamped = span.min(available.saturating_sub(used));
        spans[idx] = clamped;
        used = used.saturating_add(clamped);
    }

    if fill_count > 0 {
        let remaining = available.saturating_sub(used);
        let base = remaining / fill_count;
        let mut extra = remaining % fill_count;
        for (idx, child) in children.iter().enumerate() {
            if matches!(child.size, Size::Fill) {
                let bonus = if extra > 0 {
                    extra -= 1;
                    1
                } else {
                    0
                };
                spans[idx] = base.saturating_add(bonus);
            }
        }
    }

    spans
}

struct Pending<'a> {
    area: WinRect,
    layout: &'a Layout,
}

impl Layout {
    /// Create a left-to-right split layout with `gap` columns between children.
    pub fn horizontal(gap: i64) -> Self {
        Self {
            dir: Direction::Horizontal,
            gap: gap.max(0),
            children: Vec::new(),
        }
    }

    /// Create a top-to-bottom split layout with `gap` rows between children.
    pub fn vertical(gap: i64) -> Self {
        Self {
            dir: Direction::Vertical,
            gap: gap.max(0),
            children: Vec::new(),
        }
    }

    /// Append a named leaf pane child.
    pub fn pane(mut self, id: &'static str, size: Size) -> Self {
        self.children.push(LayoutChild {
            size,
            node: LayoutNode::Pane { id },
        });
        self
    }

    /// Append a nested split layout child.
    pub fn split(mut self, size: Size, layout: Layout) -> Self {
        self.children.push(LayoutChild {
            size,
            node: LayoutNode::Split(layout),
        });
        self
    }

    /// Compute concrete [`WinRect`] coordinates for every leaf pane using an explicit stack.
    pub fn compute(&self, area: WinRect) -> HashMap<&'static str, WinRect> {
        let mut result = HashMap::new();
        let mut stack = vec![Pending { area, layout: self }];

        while let Some(item) = stack.pop() {
            let total_axis = match item.layout.dir {
                Direction::Horizontal => item.area.width,
                Direction::Vertical => item.area.height,
            };
            let spans = allocate_spans(total_axis, item.layout.gap, &item.layout.children);
            let mut offset = 0i64;

            for (child, span) in item.layout.children.iter().zip(spans) {
                let child_rect = match item.layout.dir {
                    Direction::Horizontal => WinRect {
                        row: item.area.row,
                        col: item.area.col.saturating_add(offset),
                        width: span,
                        height: item.area.height,
                    },
                    Direction::Vertical => WinRect {
                        row: item.area.row.saturating_add(offset),
                        col: item.area.col,
                        width: item.area.width,
                        height: span,
                    },
                };
                offset = offset.saturating_add(span).saturating_add(item.layout.gap);

                match &child.node {
                    LayoutNode::Pane { id } => {
                        result.insert(*id, child_rect);
                    }
                    LayoutNode::Split(nested) => {
                        stack.push(Pending {
                            area: child_rect,
                            layout: nested,
                        });
                    }
                }
            }
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_split_respects_percent_gap_and_fill() {
        let root = Layout::horizontal(2)
            .pane("left", Size::Percent(0.5))
            .pane("right", Size::Fill);

        let area = WinRect {
            row: 2,
            col: 4,
            width: 102,
            height: 30,
        };
        let rects = root.compute(area);
        assert_eq!(
            rects.get("left"),
            Some(&WinRect {
                row: 2,
                col: 4,
                width: 50,
                height: 30,
            })
        );
        assert_eq!(
            rects.get("right"),
            Some(&WinRect {
                row: 2,
                col: 56,
                width: 50,
                height: 30,
            })
        );
    }

    #[test]
    fn nested_finder_layout_vertical_and_horizontal() {
        let root = Layout::vertical(1).pane("input", Size::Fixed(3)).split(
            Size::Fill,
            Layout::horizontal(2)
                .pane("list", Size::Percent(0.4))
                .pane("preview", Size::Fill),
        );

        let area = WinRect {
            row: 5,
            col: 10,
            width: 102,
            height: 24,
        };
        let rects = root.compute(area);

        assert_eq!(
            rects.get("input"),
            Some(&WinRect {
                row: 5,
                col: 10,
                width: 102,
                height: 3,
            })
        );
        assert_eq!(
            rects.get("list"),
            Some(&WinRect {
                row: 9,
                col: 10,
                width: 40,
                height: 20,
            })
        );
        assert_eq!(
            rects.get("preview"),
            Some(&WinRect {
                row: 9,
                col: 52,
                width: 60,
                height: 20,
            })
        );
    }

    #[test]
    fn handles_tiny_area_and_non_finite_percent_safely() {
        let root = Layout::horizontal(4)
            .pane("a", Size::Percent(f64::NAN))
            .pane("b", Size::Fixed(100))
            .pane("c", Size::Fill);
        let rects = root.compute(WinRect {
            row: 0,
            col: 0,
            width: 6,
            height: 4,
        });
        assert_eq!(rects.get("a").map(|r| r.width), Some(0));
        assert_eq!(rects.get("b").map(|r| r.width), Some(0));
        assert_eq!(rects.get("c").map(|r| r.width), Some(0));

        let centered = WinRect::centered(100, 40, f64::INFINITY, -1.0);
        assert_eq!(centered.width, 80);
        assert_eq!(centered.height, 4);
    }

    #[test]
    fn multiple_fill_panes_distribute_remainder_evenly() {
        let root = Layout::vertical(0)
            .pane("top", Size::Fill)
            .pane("mid", Size::Fill)
            .pane("bot", Size::Fill);
        let rects = root.compute(WinRect {
            row: 0,
            col: 0,
            width: 20,
            height: 10,
        });
        assert_eq!(rects.get("top").map(|r| r.height), Some(4));
        assert_eq!(rects.get("mid").map(|r| r.height), Some(3));
        assert_eq!(rects.get("bot").map(|r| r.height), Some(3));
    }
}
