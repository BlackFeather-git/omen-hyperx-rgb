use std::fmt;
use std::str::FromStr;

/// Chroma threshold below which a color is perceptually achromatic (gray/black/white)
/// and its OKLCH hue angle is mathematically undefined.
const ACHROMATIC_CHROMA_EPSILON: f64 = 1e-4;

#[inline]
fn srgb_u8_to_linear_fast(c: u8) -> f64 {
    // Exact IEC 61966-2-1 transfer function with fast branch for dark values
    if c == 0 {
        return 0.0;
    }
    if c == 255 {
        return 1.0;
    }
    let v = (c as f64) * (1.0 / 255.0);
    if v <= 0.04045 {
        v * (1.0 / 12.92)
    } else {
        ((v + 0.055) * (1.0 / 1.055)).powf(2.4)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const BLACK: Self = Self { r: 0, g: 0, b: 0 };
    pub const WHITE: Self = Self { r: 255, g: 255, b: 255 };

    #[inline]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Panic-proof hex parser supporting `RRGGBB`, `#RRGGBB`, `0xRRGGBB`, and `#RGB`.
    pub fn from_hex(s: &str) -> Result<Self, String> {
        let trimmed = s.trim();
        let clean = trimmed
            .strip_prefix('#')
            .or_else(|| trimmed.strip_prefix("0x"))
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);

        if !clean.is_ascii() {
            return Err(format!("Invalid hex color '{}': contains non-ASCII characters", s));
        }

        match clean.len() {
            6 => {
                let r = u8::from_str_radix(&clean[0..2], 16)
                    .map_err(|_| format!("Invalid red hex component in '{}'", s))?;
                let g = u8::from_str_radix(&clean[2..4], 16)
                    .map_err(|_| format!("Invalid green hex component in '{}'", s))?;
                let b = u8::from_str_radix(&clean[4..6], 16)
                    .map_err(|_| format!("Invalid blue hex component in '{}'", s))?;
                Ok(Self { r, g, b })
            }
            3 => {
                let r = u8::from_str_radix(&clean[0..1], 16)
                    .map_err(|_| format!("Invalid red hex component in '{}'", s))?;
                let g = u8::from_str_radix(&clean[1..2], 16)
                    .map_err(|_| format!("Invalid green hex component in '{}'", s))?;
                let b = u8::from_str_radix(&clean[2..3], 16)
                    .map_err(|_| format!("Invalid blue hex component in '{}'", s))?;
                Ok(Self {
                    r: (r << 4) | r,
                    g: (g << 4) | g,
                    b: (b << 4) | b,
                })
            }
            _ => Err(format!(
                "Invalid hex color '{}': must be 6 (RRGGBB) or 3 (RGB) hex digits",
                s
            )),
        }
    }

    #[inline]
    pub fn to_hex(&self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    #[inline]
    pub fn lerp(c1: Color, c2: Color, factor: f64) -> Color {
        if c1 == c2 {
            return c1;
        }
        let f = factor.clamp(0.0, 1.0);
        if f <= 0.0 {
            return c1;
        }
        if f >= 1.0 {
            return c2;
        }
        let r = (c1.r as f64 + (c2.r as f64 - c1.r as f64) * f).round() as u8;
        let g = (c1.g as f64 + (c2.g as f64 - c1.g as f64) * f).round() as u8;
        let b = (c1.b as f64 + (c2.b as f64 - c1.b as f64) * f).round() as u8;
        Color { r, g, b }
    }

    #[inline]
    pub fn max_channelwise(c1: Color, c2: Color) -> Color {
        Color {
            r: c1.r.max(c2.r),
            g: c1.g.max(c2.g),
            b: c1.b.max(c2.b),
        }
    }

    #[inline]
    pub fn scale(&self, factor: f64) -> Color {
        let f = factor.clamp(0.0, 1.0);
        if f <= 0.0 {
            return Self::BLACK;
        }
        if (f - 1.0).abs() < 1e-9 {
            return *self;
        }
        Color {
            r: (self.r as f64 * f).round() as u8,
            g: (self.g as f64 * f).round() as u8,
            b: (self.b as f64 * f).round() as u8,
        }
    }

    /// Perceptual OKLCH lightness scaling that preserves exact hue & chroma ratio at low floors.
    #[inline]
    #[allow(dead_code)]
    pub fn scale_perceptual(&self, factor: f64) -> Color {
        let f = factor.clamp(0.0, 1.0);
        if f <= 0.0 {
            return Self::BLACK;
        }
        if (f - 1.0).abs() < 1e-9 {
            return *self;
        }
        let (l, c, h) = self.to_oklch();
        Self::from_oklch(l * f, c * f, h)
    }

    #[inline]
    fn srgb_to_linear(c: u8) -> f64 {
        srgb_u8_to_linear_fast(c)
    }

    #[inline]
    fn linear_to_srgb(v: f64) -> u8 {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round().clamp(0.0, 255.0) as u8
    }

    /// Convert Color to Cartesian OKLab (L in [0..1], a in [-0.4..0.4], b in [-0.4..0.4]).
    #[inline]
    pub fn to_oklab(&self) -> (f64, f64, f64) {
        let r = Self::srgb_to_linear(self.r);
        let g = Self::srgb_to_linear(self.g);
        let b = Self::srgb_to_linear(self.b);

        // Linear sRGB to LMS
        let l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b;
        let m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b;
        let s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b;

        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();

        // LMS to OKLab
        let l_ok = 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_;
        let a_ok = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_;
        let b_ok = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_;

        (l_ok, a_ok, b_ok)
    }

    /// Convert Cartesian OKLab to linear sRGB (unclamped, used for gamut checking).
    #[inline]
    fn oklab_to_linear_srgb(l: f64, a: f64, b: f64) -> (f64, f64, f64) {
        let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).max(0.0);
        let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).max(0.0);
        let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).max(0.0);

        let l_lin = l_ * l_ * l_;
        let m_lin = m_ * m_ * m_;
        let s_lin = s_ * s_ * s_;

        let r_lin = 4.0767416621 * l_lin - 3.3077115913 * m_lin + 0.2309699292 * s_lin;
        let g_lin = -1.2684380046 * l_lin + 2.6097574011 * m_lin - 0.3413193965 * s_lin;
        let b_lin = -0.0041960863 * l_lin - 0.7034186147 * m_lin + 1.7076147010 * s_lin;

        (r_lin, g_lin, b_lin)
    }

    #[inline]
    fn is_in_srgb_gamut(r: f64, g: f64, b: f64) -> bool {
        const EPS: f64 = 1e-5;
        r >= -EPS && r <= 1.0 + EPS && g >= -EPS && g <= 1.0 + EPS && b >= -EPS && b <= 1.0 + EPS
    }

    /// Convert Cartesian OKLab to Color with Chroma gamut projection to prevent hue skew.
    pub fn from_oklab(l: f64, a: f64, b: f64) -> Self {
        let l = l.clamp(0.0, 1.0);
        if l <= 0.0 {
            return Self::BLACK;
        }
        if l >= 1.0 && (a * a + b * b) < ACHROMATIC_CHROMA_EPSILON * ACHROMATIC_CHROMA_EPSILON {
            return Self::WHITE;
        }

        let (mut r_lin, mut g_lin, mut b_lin) = Self::oklab_to_linear_srgb(l, a, b);

        // If outside sRGB gamut, binary-search chroma reduction along constant L and Hue
        // so per-channel clipping never distorts the perceived hue.
        if !Self::is_in_srgb_gamut(r_lin, g_lin, b_lin) {
            let mut low = 0.0;
            let mut high = 1.0;
            for _ in 0..8 {
                let mid = 0.5 * (low + high);
                let (tr, tg, tb) = Self::oklab_to_linear_srgb(l, a * mid, b * mid);
                if Self::is_in_srgb_gamut(tr, tg, tb) {
                    low = mid;
                    r_lin = tr;
                    g_lin = tg;
                    b_lin = tb;
                } else {
                    high = mid;
                }
            }
        }

        Self {
            r: Self::linear_to_srgb(r_lin),
            g: Self::linear_to_srgb(g_lin),
            b: Self::linear_to_srgb(b_lin),
        }
    }

    /// Convert Color to OKLCH (L in [0..1], C in [0..0.4], H in [0..2*PI] radians).
    #[inline]
    pub fn to_oklch(&self) -> (f64, f64, f64) {
        let (l_ok, a_ok, b_ok) = self.to_oklab();
        let c = (a_ok * a_ok + b_ok * b_ok).sqrt();
        let h = if c < ACHROMATIC_CHROMA_EPSILON {
            0.0
        } else {
            b_ok.atan2(a_ok).rem_euclid(std::f64::consts::TAU)
        };
        (l_ok, c, h)
    }

    /// Convert OKLCH to Color with automatic gamut mapping.
    #[inline]
    pub fn from_oklch(l: f64, c: f64, h: f64) -> Self {
        let c = c.max(0.0);
        let a = c * h.cos();
        let b = c * h.sin();
        Self::from_oklab(l, a, b)
    }

    /// Perceptual OKLCH Interpolation with Achromatic Hue Locking.
    /// Eliminates muddy intermediate tones AND prevents false rainbow swirls when
    /// interpolating to/from pure White (#FFFFFF), Black (#000000), or neutral Grays.
    pub fn lerp_oklch(c1: Color, c2: Color, factor: f64) -> Color {
        if c1 == c2 {
            return c1;
        }
        let f = factor.clamp(0.0, 1.0);
        if f <= 0.0 {
            return c1;
        }
        if f >= 1.0 {
            return c2;
        }

        let (l1, chroma1, h1) = c1.to_oklch();
        let (l2, chroma2, h2) = c2.to_oklch();

        let l = l1 + (l2 - l1) * f;
        let c = chroma1 + (chroma2 - chroma1) * f;

        let achromatic1 = chroma1 < ACHROMATIC_CHROMA_EPSILON;
        let achromatic2 = chroma2 < ACHROMATIC_CHROMA_EPSILON;

        let h = match (achromatic1, achromatic2) {
            (true, true) => 0.0,
            (true, false) => h2, // Lock hue to c2 when fading out of black/white/gray
            (false, true) => h1, // Lock hue to c1 when fading into black/white/gray
            (false, false) => {
                let mut diff_h = (h2 - h1).rem_euclid(std::f64::consts::TAU);
                if diff_h > std::f64::consts::PI {
                    diff_h -= std::f64::consts::TAU;
                }
                (h1 + diff_h * f).rem_euclid(std::f64::consts::TAU)
            }
        };

        Self::from_oklch(l, c, h)
    }

    /// Cartesian OKLab interpolation (smooth direct path through perceptual space).
    #[allow(dead_code)]
    pub fn lerp_oklab(c1: Color, c2: Color, factor: f64) -> Color {
        if c1 == c2 {
            return c1;
        }
        let f = factor.clamp(0.0, 1.0);
        let (l1, a1, b1) = c1.to_oklab();
        let (l2, a2, b2) = c2.to_oklab();
        Self::from_oklab(
            l1 + (l2 - l1) * f,
            a1 + (a2 - a1) * f,
            b1 + (b2 - b1) * f,
        )
    }

    /// Blend a secondary interference wave over a primary color in perceptual OKLCH space.
    #[allow(dead_code)]
    #[inline]
    pub fn blend_oklch(primary: Color, secondary: Color, opacity: f64) -> Color {
        Self::lerp_oklch(primary, secondary, opacity)
    }

    #[inline]
    pub fn to_ansi_block(&self) -> String {
        format!("\x1b[48;2;{};{};{}m  \x1b[0m", self.r, self.g, self.b)
    }

    #[inline]
    pub fn to_ansi_wide_bar(&self, width: usize) -> String {
        let blocks = "█".repeat(width);
        format!(
            "\x1b[48;2;{};{};{}m\x1b[38;2;{};{};{}m{}\x1b[0m",
            self.r, self.g, self.b, self.r, self.g, self.b, blocks
        )
    }

    pub fn to_hsl(&self) -> (f64, f64, f64) {
        let r = self.r as f64 / 255.0;
        let g = self.g as f64 / 255.0;
        let b = self.b as f64 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let l = (max + min) / 2.0;
        if d <= 1e-7 {
            return (0.0, 0.0, l);
        }
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let mut h = if (max - r).abs() < 1e-7 {
            (g - b) / d + (if g < b { 6.0 } else { 0.0 })
        } else if (max - g).abs() < 1e-7 {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h *= 60.0;
        (h, s, l)
    }

    pub fn from_hsl(h: f64, s: f64, l: f64) -> Self {
        let h = h.rem_euclid(360.0);
        let s = s.clamp(0.0, 1.0);
        let l = l.clamp(0.0, 1.0);
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = l - c / 2.0;
        let (r1, g1, b1) = match h as u32 {
            0..=59 => (c, x, 0.0),
            60..=119 => (x, c, 0.0),
            120..=179 => (0.0, c, x),
            180..=239 => (0.0, x, c),
            240..=299 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Color {
            r: ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            g: ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            b: ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }

    pub fn boost_vibrancy(&self) -> Self {
        let (h, s, l) = self.to_hsl();
        // Guard achromatic colors (black, white, pure gray) from turning bright red (h=0)
        if s < 0.04 || l < 0.02 || l > 0.98 {
            return *self;
        }
        // Boost saturation to at least 85%
        let boosted_s = (s * 1.5 + 0.35).clamp(0.85, 1.0);
        // Clamp lightness to the vibrant LED sweet-spot (45%..60%)
        let boosted_l = l.clamp(0.45, 0.60);
        Self::from_hsl(h, boosted_s, boosted_l)
    }

    pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> Self {
        let h = h.rem_euclid(360.0);
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);

        let c = v * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = v - c;

        let (r1, g1, b1) = match h as u32 {
            0..=59 => (c, x, 0.0),
            60..=119 => (x, c, 0.0),
            120..=179 => (0.0, c, x),
            180..=239 => (0.0, x, c),
            240..=299 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };

        Color {
            r: ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            g: ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            b: ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        }
    }
}

impl FromStr for Color {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_hex(s)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.to_hex())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_oklch_roundtrip() {
        let colors = [
            Color::new(255, 0, 0),
            Color::new(0, 255, 0),
            Color::new(0, 0, 255),
            Color::new(106, 44, 255), // Violet
            Color::new(0, 229, 255),  // Cyan
            Color::new(255, 255, 255),
            Color::new(10, 10, 10),
        ];
        for col in colors {
            let (l, c, h) = col.to_oklch();
            let recovered = Color::from_oklch(l, c, h);
            assert!(
                (col.r as i16 - recovered.r as i16).abs() <= 2,
                "Red mismatch for {:?}",
                col
            );
            assert!(
                (col.g as i16 - recovered.g as i16).abs() <= 2,
                "Green mismatch for {:?}",
                col
            );
            assert!(
                (col.b as i16 - recovered.b as i16).abs() <= 2,
                "Blue mismatch for {:?}",
                col
            );
        }
    }

    #[test]
    fn test_oklch_lerp_endpoints() {
        let c1 = Color::from_hex("6A2CFF").unwrap();
        let c2 = Color::from_hex("00E5FF").unwrap();

        let start = Color::lerp_oklch(c1, c2, 0.0);
        assert_eq!(start.to_hex(), c1.to_hex());

        let end = Color::lerp_oklch(c1, c2, 1.0);
        assert_eq!(end.to_hex(), c2.to_hex());
    }

    #[test]
    fn test_oklch_achromatic_hue_lock() {
        // Interpolating pure Violet to pure White must NEVER drift in hue due to White's float noise
        let violet = Color::from_hex("7B4DFF").unwrap();
        let (_, _, h_violet) = violet.to_oklch();

        let mid = Color::lerp_oklch(violet, Color::WHITE, 0.5);
        let (_, _, h_mid) = mid.to_oklch();

        let mut hue_diff = (h_violet - h_mid).abs();
        if hue_diff > std::f64::consts::PI {
            hue_diff = std::f64::consts::TAU - hue_diff;
        }
        assert!(
            hue_diff < 0.08,
            "Hue drifted during fade to white: expected ~{:.3} rad, got {:.3} rad",
            h_violet,
            h_mid
        );
    }

    #[test]
    fn test_oklch_no_gray_dip() {
        let red = Color::new(255, 0, 0);
        let green = Color::new(0, 255, 0);

        let srgb_mid = Color::lerp(red, green, 0.5);
        let oklch_mid = Color::lerp_oklch(red, green, 0.5);

        let (l_srgb, _, _) = srgb_mid.to_oklch();
        let (l_oklch, _, _) = oklch_mid.to_oklch();

        assert!(
            l_oklch > l_srgb,
            "OKLCH perceptual lightness ({}) should exceed sRGB interpolated lightness ({})",
            l_oklch,
            l_srgb
        );
    }

    #[test]
    fn test_utf8_and_shorthand_from_hex() {
        // Multi-byte UTF-8 of 6 bytes total ("f00" + 3-byte '€') must return Err, never panic!
        assert!(Color::from_hex("f00€").is_err());
        assert_eq!(Color::from_hex("#0F8").unwrap(), Color::new(0x00, 0xFF, 0x88));
        assert_eq!(
            Color::from_hex("0x6A2CFF").unwrap(),
            Color::new(0x6A, 0x2C, 0xFF)
        );
    }
}