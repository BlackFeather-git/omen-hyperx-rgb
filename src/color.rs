use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_hex(s: &str) -> Result<Self, String> {
        let clean = s.trim().trim_start_matches('#');
        if clean.len() != 6 {
            return Err(format!("Invalid hex color '{}': must be 6 hex digits", s));
        }
        let r = u8::from_str_radix(&clean[0..2], 16)
            .map_err(|_| format!("Invalid hex component in '{}'", s))?;
        let g = u8::from_str_radix(&clean[2..4], 16)
            .map_err(|_| format!("Invalid hex component in '{}'", s))?;
        let b = u8::from_str_radix(&clean[4..6], 16)
            .map_err(|_| format!("Invalid hex component in '{}'", s))?;
        Ok(Self { r, g, b })
    }

    pub fn to_hex(&self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn lerp(c1: Color, c2: Color, factor: f64) -> Color {
        let f = factor.clamp(0.0, 1.0);
        let r = (c1.r as f64 + (c2.r as f64 - c1.r as f64) * f).round() as u8;
        let g = (c1.g as f64 + (c2.g as f64 - c1.g as f64) * f).round() as u8;
        let b = (c1.b as f64 + (c2.b as f64 - c1.b as f64) * f).round() as u8;
        Color { r, g, b }
    }

    pub fn scale(&self, factor: f64) -> Color {
        let f = factor.clamp(0.0, 1.0);
        Color {
            r: (self.r as f64 * f).round() as u8,
            g: (self.g as f64 * f).round() as u8,
            b: (self.b as f64 * f).round() as u8,
        }
    }

    // Convert sRGB channel [0..255] to linear light [0.0..1.0]
    fn srgb_to_linear(c: u8) -> f64 {
        let v = (c as f64) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }

    // Convert linear light [0.0..1.0] to sRGB channel [0..255]
    fn linear_to_srgb(v: f64) -> u8 {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round().clamp(0.0, 255.0) as u8
    }

    // Convert Color to OKLCH (L in [0..1], C in [0..0.4], H in [0..2*PI] radians)
    pub fn to_oklch(&self) -> (f64, f64, f64) {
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

        // OKLab to OKLCH
        let c = (a_ok * a_ok + b_ok * b_ok).sqrt();
        let h = b_ok.atan2(a_ok).rem_euclid(std::f64::consts::TAU);

        (l_ok, c, h)
    }

    // Convert OKLCH to Color
    pub fn from_oklch(l: f64, c: f64, h: f64) -> Self {
        let a = c * h.cos();
        let b = c * h.sin();

        // OKLab to LMS
        let l_ = l + 0.3963377774 * a + 0.2158037573 * b;
        let m_ = l - 0.1055613458 * a - 0.0638541728 * b;
        let s_ = l - 0.0894841775 * a - 1.2914855480 * b;

        let l_lin = l_ * l_ * l_;
        let m_lin = m_ * m_ * m_;
        let s_lin = s_ * s_ * s_;

        // LMS to linear sRGB
        let r_lin = 4.0767416621 * l_lin - 3.3077115913 * m_lin + 0.2309699292 * s_lin;
        let g_lin = -1.2684380046 * l_lin + 2.6097574011 * m_lin - 0.3413193965 * s_lin;
        let b_lin = -0.0041960863 * l_lin - 0.7034186147 * m_lin + 1.7076147010 * s_lin;

        Self {
            r: Self::linear_to_srgb(r_lin),
            g: Self::linear_to_srgb(g_lin),
            b: Self::linear_to_srgb(b_lin),
        }
    }

    // Perceptual OKLCH Linear Interpolation (eliminates muddy intermediate tones)
    pub fn lerp_oklch(c1: Color, c2: Color, factor: f64) -> Color {
        let f = factor.clamp(0.0, 1.0);
        let (l1, chroma1, h1) = c1.to_oklch();
        let (l2, chroma2, h2) = c2.to_oklch();

        let l = l1 + (l2 - l1) * f;
        let c = chroma1 + (chroma2 - chroma1) * f;

        // Circular shortest path for Hue
        let mut diff_h = (h2 - h1).rem_euclid(std::f64::consts::TAU);
        if diff_h > std::f64::consts::PI {
            diff_h -= std::f64::consts::TAU;
        }
        let h = (h1 + diff_h * f).rem_euclid(std::f64::consts::TAU);

        Self::from_oklch(l, c, h)
    }

    pub fn to_ansi_block(&self) -> String {
        format!("\x1b[48;2;{};{};{}m  \x1b[0m", self.r, self.g, self.b)
    }

    pub fn to_hsl(&self) -> (f64, f64, f64) {
        let r = self.r as f64 / 255.0;
        let g = self.g as f64 / 255.0;
        let b = self.b as f64 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let l = (max + min) / 2.0;
        if d == 0.0 {
            return (0.0, 0.0, l);
        }
        let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
        let mut h = if max == r {
            (g - b) / d + (if g < b { 6.0 } else { 0.0 })
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h *= 60.0;
        (h, s, l)
    }

    pub fn from_hsl(h: f64, s: f64, l: f64) -> Self {
        let h = (h % 360.0 + 360.0) % 360.0;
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
            r: ((r1 + m) * 255.0).round() as u8,
            g: ((g1 + m) * 255.0).round() as u8,
            b: ((b1 + m) * 255.0).round() as u8,
        }
    }

    pub fn boost_vibrancy(&self) -> Self {
        let (h, s, l) = self.to_hsl();
        // Boost saturation to at least 85%
        let boosted_s = (s * 1.5 + 0.35).clamp(0.85, 1.0);
        // Clamp lightness to the vibrant LED sweet-spot (45%..60%)
        let boosted_l = l.clamp(0.45, 0.60);
        Self::from_hsl(h, boosted_s, boosted_l)
    }

    pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> Self {
        let h = (h % 360.0 + 360.0) % 360.0;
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
            r: ((r1 + m) * 255.0).round() as u8,
            g: ((g1 + m) * 255.0).round() as u8,
            b: ((b1 + m) * 255.0).round() as u8,
        }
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
            // Tolerances within 2 intensity levels due to 8-bit quantization
            assert!((col.r as i16 - recovered.r as i16).abs() <= 2, "Red mismatch for {:?}", col);
            assert!((col.g as i16 - recovered.g as i16).abs() <= 2, "Green mismatch for {:?}", col);
            assert!((col.b as i16 - recovered.b as i16).abs() <= 2, "Blue mismatch for {:?}", col);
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
    fn test_oklch_no_gray_dip() {
        // Red to Cyan or Magenta to Green transitions typically show muddy gray dips in sRGB
        // e.g. Magenta (FF00FF) to Cyan (00FFFF) or Violet (6A2CFF) to Amber (FFB000)
        let red = Color::new(255, 0, 0);
        let green = Color::new(0, 255, 0);

        let srgb_mid = Color::lerp(red, green, 0.5); // Midpoint in sRGB is (128, 128, 0) = muddy dark olive
        let oklch_mid = Color::lerp_oklch(red, green, 0.5); // Interpolates through yellow with perceptual lightness

        let (l_srgb, _, _) = srgb_mid.to_oklch();
        let (l_oklch, _, _) = oklch_mid.to_oklch();

        assert!(
            l_oklch > l_srgb,
            "OKLCH perceptual lightness ({}) should exceed sRGB interpolated lightness ({})",
            l_oklch,
            l_srgb
        );
    }

}

