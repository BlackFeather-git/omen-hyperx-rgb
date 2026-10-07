use crate::color::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarmonyMode {
    Analogous,
    Complementary,
    Triad,
    Split,
}

impl HarmonyMode {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "analog" | "analogous" => Some(Self::Analogous),
            "complementary" | "comp" => Some(Self::Complementary),
            "triad" | "triadic" => Some(Self::Triad),
            "split" | "split-comp" => Some(Self::Split),
            _ => None,
        }
    }
}

pub struct PaletteHarmonizer;

impl PaletteHarmonizer {
    /// Generates a cohesive 4-zone palette [WASD, Left, Center, Right] from a seed color.
    /// WASD receives an accent/highlight tone, while Left -> Center -> Right form a harmonic progression.
    pub fn generate(mode: HarmonyMode, seed: &Color) -> [Color; 4] {
        let (h, s, l) = seed.to_hsl();

        match mode {
            HarmonyMode::Analogous => {
                // Smooth neighboring hue arc (-30 deg to +40 deg)
                let c_left = Color::from_hsl(h - 30.0, s, l * 0.90);
                let c_wasd = Color::from_hsl(h, (s * 1.2).clamp(0.0, 1.0), (l * 1.15).clamp(0.0, 1.0));
                let c_center = Color::from_hsl(h + 20.0, s, l);
                let c_right = Color::from_hsl(h + 45.0, s, l * 0.85);
                [c_wasd, c_left, c_center, c_right]
            }
            HarmonyMode::Complementary => {
                // Opposite 180 deg contrast: WASD pops with complementary tone
                let comp_h = h + 180.0;
                let c_wasd = Color::from_hsl(comp_h, (s * 1.25).clamp(0.0, 1.0), (l * 1.20).clamp(0.0, 1.0));
                let c_left = Color::from_hsl(h - 15.0, s * 0.85, l * 0.80);
                let c_center = Color::from_hsl(h, s, l);
                let c_right = Color::from_hsl(h + 15.0, s * 0.85, l * 0.80);
                [c_wasd, c_left, c_center, c_right]
            }
            HarmonyMode::Triad => {
                // 120 deg triangle across the color wheel
                let h1 = h;
                let h2 = h + 120.0;
                let h3 = h + 240.0;
                let c_wasd = Color::from_hsl(h2, (s * 1.2).clamp(0.0, 1.0), (l * 1.15).clamp(0.0, 1.0));
                let c_left = Color::from_hsl(h1, s, l * 0.90);
                let c_center = Color::from_hsl(h3, s, l);
                let c_right = Color::from_hsl(h1 + 25.0, s * 0.85, l * 0.75);
                [c_wasd, c_left, c_center, c_right]
            }
            HarmonyMode::Split => {
                // Split-complementary (150 deg and 210 deg)
                let c_wasd = Color::from_hsl(h + 180.0, s, l * 1.10);
                let c_left = Color::from_hsl(h + 150.0, s * 0.90, l * 0.85);
                let c_center = Color::from_hsl(h, s, l);
                let c_right = Color::from_hsl(h + 210.0, s * 0.90, l * 0.85);
                [c_wasd, c_left, c_center, c_right]
            }
        }
    }
}
