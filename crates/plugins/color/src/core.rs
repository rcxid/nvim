//! Pure Rust hex color scanner, alpha blender, and contrast helper (zero `mlua`).

/// 8-bit RGB color triplet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const DEFAULT_DARK_BG: Self = Self {
        r: 0x1e,
        g: 0x22,
        b: 0x29,
    };

    /// Format as lowercase `#rrggbb`.
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Format as 6 lowercase hex digits without `#` (safe for highlight group names).
    pub fn to_key(self) -> String {
        format!("{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Pick a readable foreground (`#111111` or `#ffffff`) using perceived luminance.
    pub fn contrast_fg(self) -> &'static str {
        // Weighted integer approximation of Rec. 709 relative luminance (0..=255_000).
        let luma = u32::from(self.r) * 213 + u32::from(self.g) * 715 + u32::from(self.b) * 72;
        if luma > 135_000 { "#111111" } else { "#ffffff" }
    }

    /// Alpha-composite `self` with opacity `alpha` (`0..=255`) over `bg`.
    pub fn blend_over(self, alpha: u8, bg: Self) -> Self {
        let a = u32::from(alpha);
        let inv = 255 - a;
        let mix = |fg: u8, back: u8| -> u8 {
            let val = (u32::from(fg) * a + u32::from(back) * inv + 127) / 255;
            // safe: weighted average of two u8 values is always in `0..=255`.
            val.min(255) as u8
        };
        Self {
            r: mix(self.r, bg.r),
            g: mix(self.g, bg.g),
            b: mix(self.b, bg.b),
        }
    }
}

/// A matched hex color literal inside a single line (0-based byte offsets `[col_start, col_end)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorMatch {
    pub col_start: usize,
    pub col_end: usize,
    pub rgb: Rgb,
    pub hex: String,
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_byte_pair(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_val(hi)? << 4) | hex_val(lo)?)
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn parse_hex_digits(digits: &[u8], bg: Rgb) -> Option<Rgb> {
    match digits.len() {
        3 => {
            let r = hex_val(digits[0])?;
            let g = hex_val(digits[1])?;
            let b = hex_val(digits[2])?;
            Some(Rgb {
                r: (r << 4) | r,
                g: (g << 4) | g,
                b: (b << 4) | b,
            })
        }
        6 => Some(Rgb {
            r: parse_byte_pair(digits[0], digits[1])?,
            g: parse_byte_pair(digits[2], digits[3])?,
            b: parse_byte_pair(digits[4], digits[5])?,
        }),
        8 => {
            let fg = Rgb {
                r: parse_byte_pair(digits[0], digits[1])?,
                g: parse_byte_pair(digits[2], digits[3])?,
                b: parse_byte_pair(digits[4], digits[5])?,
            };
            let alpha = parse_byte_pair(digits[6], digits[7])?;
            Some(fg.blend_over(alpha, bg))
        }
        _ => None,
    }
}

/// Scan `line` for valid `#RGB`, `#RRGGBB`, and `#RRGGBBAA` color literals.
pub fn scan_hex_colors(line: &str, bg: Rgb) -> Vec<ColorMatch> {
    let bytes = line.as_bytes();
    let mut matches = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'#' {
            i += 1;
            continue;
        }
        // Reject `#` directly preceded by an identifier character (e.g. `foo#123456`).
        if i > 0 && is_word_byte(bytes[i - 1]) {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_hexdigit() {
            end += 1;
        }
        // Reject if followed by a non-hex word character (e.g. `#abcxyz`).
        if end < bytes.len() && is_word_byte(bytes[end]) {
            i = end + 1;
            continue;
        }
        let digits = &bytes[start..end];
        if let Some(rgb) = parse_hex_digits(digits, bg) {
            matches.push(ColorMatch {
                col_start: i,
                col_end: end,
                rgb,
                hex: rgb.to_hex(),
            });
            i = end;
        } else {
            i = start;
        }
    }

    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_short_full_and_alpha_hex_colors() {
        let line = r##"a = "#0f8", b = "#1ABC9C", c = "#ffffff80""##;
        let found = scan_hex_colors(line, Rgb::DEFAULT_DARK_BG);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].hex, "#00ff88");
        assert_eq!(&line[found[0].col_start..found[0].col_end], "#0f8");
        assert_eq!(found[1].hex, "#1abc9c");
        assert_eq!(&line[found[1].col_start..found[1].col_end], "#1ABC9C");
        assert_ne!(found[2].hex, "#ffffff"); // alpha-blended against dark bg
    }

    #[test]
    fn rejects_invalid_lengths_and_word_boundaries() {
        let line = "foo#123456 #12345 #1234567 #123456789 #abcdefg #12 #aabbcc";
        let found = scan_hex_colors(line, Rgb::DEFAULT_DARK_BG);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].hex, "#aabbcc");
    }

    #[test]
    fn contrast_fg_picks_dark_on_bright_and_light_on_dark() {
        assert_eq!(
            Rgb {
                r: 0x1e,
                g: 0x22,
                b: 0x29
            }
            .contrast_fg(),
            "#ffffff"
        );
        assert_eq!(
            Rgb {
                r: 0xaa,
                g: 0xed,
                b: 0xc1
            }
            .contrast_fg(),
            "#111111"
        );
    }
}
