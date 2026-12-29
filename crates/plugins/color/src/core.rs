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

/// Output format for in-place color conversion under the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorFormat {
    Hex,
    Rgb,
    Hsl,
}

/// Replacement span returned by [`convert_color_at_col`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacedColor {
    pub col_start: usize,
    pub col_end: usize,
    pub text: String,
}

struct ParsedFuncColor {
    col_end: usize,
    rgb: Rgb,
}

fn parse_alpha(token: &str) -> Option<u8> {
    let trimmed = token.trim();
    let ratio = if let Some(pct) = trimmed.strip_suffix('%') {
        pct.trim().parse::<f64>().ok()? / 100.0
    } else {
        trimmed.parse::<f64>().ok()?
    };
    if !ratio.is_finite() {
        return None;
    }
    let clamped = (ratio.clamp(0.0, 1.0) * 255.0).round();
    // safe: `clamped` is finite and clamped to `0.0..=255.0`.
    Some(clamped as u8)
}

fn parse_u8_channel(token: &str) -> Option<u8> {
    let trimmed = token.trim();
    if let Some(pct) = trimmed.strip_suffix('%') {
        let v = pct.trim().parse::<f64>().ok()?;
        if !v.is_finite() || !(0.0..=100.0).contains(&v) {
            return None;
        }
        // safe: value is finite and bounded to `0.0..=255.0`.
        return Some((v * 2.55).round() as u8);
    }
    trimmed.parse::<u8>().ok()
}

fn parse_percent_unit(token: &str) -> Option<f64> {
    let pct = token.trim().strip_suffix('%')?;
    let v = pct.trim().parse::<f64>().ok()?;
    if !v.is_finite() || !(0.0..=100.0).contains(&v) {
        return None;
    }
    Some(v / 100.0)
}

fn hsl_to_rgb(h_deg: f64, s: f64, l: f64) -> Rgb {
    let h = h_deg.rem_euclid(360.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let m = l - c / 2.0;

    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    let to_u8 = |v: f64| -> u8 {
        let scaled = ((v + m).clamp(0.0, 1.0) * 255.0).round();
        // safe: `scaled` is finite and clamped to `0.0..=255.0`.
        scaled as u8
    };
    Rgb {
        r: to_u8(r1),
        g: to_u8(g1),
        b: to_u8(b1),
    }
}

fn rgb_to_hsl_string(rgb: Rgb) -> String {
    let r = f64::from(rgb.r) / 255.0;
    let g = f64::from(rgb.g) / 255.0;
    let b = f64::from(rgb.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let l = (max + min) / 2.0;

    let (h, s) = if delta.abs() < f64::EPSILON {
        (0.0, 0.0)
    } else {
        let s = delta / (1.0 - (2.0 * l - 1.0).abs());
        let h = if (max - r).abs() < f64::EPSILON {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (max - g).abs() < f64::EPSILON {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        (h, s)
    };

    // safe: rounded hue/saturation/lightness fit cleanly inside `i32`.
    let h_i = h.round() as i32;
    let s_i = (s * 100.0).round() as i32;
    let l_i = (l * 100.0).round() as i32;
    format!("hsl({h_i}, {s_i}%, {l_i}%)")
}

fn try_parse_func_color(line: &str, start: usize, bg: Rgb) -> Option<ParsedFuncColor> {
    let bytes = line.as_bytes();
    if start > 0 && is_word_byte(bytes[start - 1]) {
        return None;
    }
    let tail = &line[start..];
    let lower_prefix_end = tail.find('(')?;
    let raw_name = &tail[..lower_prefix_end];
    let name_len = raw_name.len();
    if name_len < 3 || name_len > 4 || !raw_name.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let close_rel = tail[lower_prefix_end + 1..].find(')')?;
    let args_str = &tail[lower_prefix_end + 1..lower_prefix_end + 1 + close_rel];
    let parts: Vec<&str> = args_str.split(',').collect();
    let col_end = start + lower_prefix_end + 1 + close_rel + 1;

    let name = raw_name.to_ascii_lowercase();
    let rgb = match name.as_str() {
        "rgb" => {
            if parts.len() != 3 {
                return None;
            }
            Rgb {
                r: parse_u8_channel(parts[0])?,
                g: parse_u8_channel(parts[1])?,
                b: parse_u8_channel(parts[2])?,
            }
        }
        "rgba" => {
            if parts.len() != 4 {
                return None;
            }
            let fg = Rgb {
                r: parse_u8_channel(parts[0])?,
                g: parse_u8_channel(parts[1])?,
                b: parse_u8_channel(parts[2])?,
            };
            let alpha = parse_alpha(parts[3])?;
            fg.blend_over(alpha, bg)
        }
        "hsl" => {
            if parts.len() != 3 {
                return None;
            }
            let h = parts[0].trim().parse::<f64>().ok()?;
            if !h.is_finite() {
                return None;
            }
            let s = parse_percent_unit(parts[1])?;
            let l = parse_percent_unit(parts[2])?;
            hsl_to_rgb(h, s, l)
        }
        "hsla" => {
            if parts.len() != 4 {
                return None;
            }
            let h = parts[0].trim().parse::<f64>().ok()?;
            if !h.is_finite() {
                return None;
            }
            let s = parse_percent_unit(parts[1])?;
            let l = parse_percent_unit(parts[2])?;
            let alpha = parse_alpha(parts[3])?;
            hsl_to_rgb(h, s, l).blend_over(alpha, bg)
        }
        _ => return None,
    };

    Some(ParsedFuncColor { col_end, rgb })
}

/// Scan `line` for `#RGB`, `#RRGGBB`, `#RRGGBBAA`, `rgb()`, `rgba()`, `hsl()`, and `hsla()`.
pub fn scan_colors(line: &str, bg: Rgb) -> Vec<ColorMatch> {
    let mut matches = scan_hex_colors(line, bg);
    let bytes = line.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let ch = bytes[i].to_ascii_lowercase();
        if ch == b'r' || ch == b'h' {
            if let Some(parsed) = try_parse_func_color(line, i, bg) {
                matches.push(ColorMatch {
                    col_start: i,
                    col_end: parsed.col_end,
                    rgb: parsed.rgb,
                    hex: parsed.rgb.to_hex(),
                });
                i = parsed.col_end;
                continue;
            }
        }
        i += 1;
    }

    matches.sort_by_key(|m| m.col_start);
    matches
}

/// Convert the color literal covering 0-based byte column `col` to `target` format.
pub fn convert_color_at_col(
    line: &str,
    col: usize,
    bg: Rgb,
    target: Option<ColorFormat>,
) -> Option<ReplacedColor> {
    let found = scan_colors(line, bg)
        .into_iter()
        .find(|m| col >= m.col_start && col < m.col_end)?;
    let raw = &line[found.col_start..found.col_end];
    let format = target.unwrap_or_else(|| {
        if raw.starts_with('#') {
            ColorFormat::Rgb
        } else if raw.to_ascii_lowercase().starts_with("rgb") {
            ColorFormat::Hsl
        } else {
            ColorFormat::Hex
        }
    });
    let text = match format {
        ColorFormat::Hex => found.rgb.to_hex(),
        ColorFormat::Rgb => format!("rgb({}, {}, {})", found.rgb.r, found.rgb.g, found.rgb.b),
        ColorFormat::Hsl => rgb_to_hsl_string(found.rgb),
    };
    Some(ReplacedColor {
        col_start: found.col_start,
        col_end: found.col_end,
        text,
    })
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
    fn scans_rgb_rgba_hsl_and_hsla_colors() {
        let line = "rgb(255, 0, 128) rgba(255, 255, 255, 0.5) hsl(120, 100%, 50%) hsla(0, 100%, 50%, 1) myrgb(1,2,3)";
        let found = scan_colors(line, Rgb::DEFAULT_DARK_BG);
        assert_eq!(found.len(), 4);
        assert_eq!(found[0].hex, "#ff0080");
        assert_ne!(found[1].hex, "#ffffff");
        assert_eq!(found[2].hex, "#00ff00");
        assert_eq!(found[3].hex, "#ff0000");
    }

    #[test]
    fn converts_color_under_cursor_and_cycles_formats() {
        let line = "color: #ff0000;";
        let to_rgb = convert_color_at_col(line, 9, Rgb::DEFAULT_DARK_BG, None);
        assert_eq!(
            to_rgb,
            Some(ReplacedColor {
                col_start: 7,
                col_end: 14,
                text: "rgb(255, 0, 0)".into(),
            })
        );

        let line_rgb = "color: rgb(255, 0, 0);";
        let to_hsl = convert_color_at_col(line_rgb, 10, Rgb::DEFAULT_DARK_BG, None);
        assert_eq!(
            to_hsl,
            Some(ReplacedColor {
                col_start: 7,
                col_end: 21,
                text: "hsl(0, 100%, 50%)".into(),
            })
        );

        let line_hsl = "color: hsl(0, 100%, 50%);";
        let to_hex = convert_color_at_col(line_hsl, 10, Rgb::DEFAULT_DARK_BG, None);
        assert_eq!(
            to_hex,
            Some(ReplacedColor {
                col_start: 7,
                col_end: 24,
                text: "#ff0000".into(),
            })
        );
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
