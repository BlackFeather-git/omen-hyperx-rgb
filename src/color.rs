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
