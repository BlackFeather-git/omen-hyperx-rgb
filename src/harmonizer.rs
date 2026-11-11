use std::f64::consts::TAU;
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
    /// Uses cylindrical OKLCH with radian angle wrapping for perceptual lightness and hue uniformity.
    pub fn generate(mode: HarmonyMode, seed: &Color) -> [Color; 4] {
        let (l, c, h) = seed.to_oklch();

        // Convert degree angle shifts to radians [0..TAU)
        let wrap_deg = |deg: f64| (h + deg.to_radians()).rem_euclid(TAU);

        match mode {
            HarmonyMode::Analogous => {
                // Neighboring hues: -30 deg to +30 deg
                let c_wasd = Color::from_oklch((l * 1.15).clamp(0.0, 1.0), (c * 1.10).max(0.0), h);
                let c_left = Color::from_oklch((l * 0.90).clamp(0.0, 1.0), c, wrap_deg(-30.0));
                let c_center = Color::from_oklch(l, c, h);
                let c_right = Color::from_oklch((l * 0.80).clamp(0.0, 1.0), (c * 0.90).max(0.0), wrap_deg(30.0));
                [c_wasd, c_left, c_center, c_right]
            }
            HarmonyMode::Complementary => {
                // Opposite 180 degrees: WASD pops with complementary tone
                let c_wasd = Color::from_oklch((l * 1.10).clamp(0.0, 1.0), (c * 1.20).max(0.0), wrap_deg(180.0));
                let c_left = Color::from_oklch((l * 0.85).clamp(0.0, 1.0), (c * 0.80).max(0.0), wrap_deg(-15.0));
                let c_center = Color::from_oklch(l, c, h);
                let c_right = Color::from_oklch((l * 0.80).clamp(0.0, 1.0), (c * 0.80).max(0.0), wrap_deg(15.0));
                [c_wasd, c_left, c_center, c_right]
            }
            HarmonyMode::Triad => {
                // 120 degrees apart across perceptual color space
                let c_wasd = Color::from_oklch((l * 1.15).clamp(0.0, 1.0), (c * 1.10).max(0.0), wrap_deg(120.0));
                let c_left = Color::from_oklch((l * 0.90).clamp(0.0, 1.0), c, h);
                let c_center = Color::from_oklch(l, c, wrap_deg(240.0));
                let c_right = Color::from_oklch((l * 0.80).clamp(0.0, 1.0), (c * 0.85).max(0.0), wrap_deg(25.0));
                [c_wasd, c_left, c_center, c_right]
            }
            HarmonyMode::Split => {
                // Split-Complementary: 150 and 210 degrees
                let c_wasd = Color::from_oklch((l * 1.10).clamp(0.0, 1.0), c, wrap_deg(180.0));
                let c_left = Color::from_oklch((l * 0.90).clamp(0.0, 1.0), (c * 0.90).max(0.0), wrap_deg(150.0));
                let c_center = Color::from_oklch(l, c, h);
                let c_right = Color::from_oklch((l * 0.85).clamp(0.0, 1.0), (c * 0.90).max(0.0), wrap_deg(210.0));
                [c_wasd, c_left, c_center, c_right]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_harmony_mode_from_str() {
        assert_eq!(HarmonyMode::from_str("analog"), Some(HarmonyMode::Analogous));
        assert_eq!(HarmonyMode::from_str("comp"), Some(HarmonyMode::Complementary));
        assert_eq!(HarmonyMode::from_str("triad"), Some(HarmonyMode::Triad));
        assert_eq!(HarmonyMode::from_str("split"), Some(HarmonyMode::Split));
        assert_eq!(HarmonyMode::from_str("invalid"), None);
    }

    #[test]
    fn test_palette_generation_deterministic() {
        let seed = Color::new(0, 180, 255);
        let pal1 = PaletteHarmonizer::generate(HarmonyMode::Analogous, &seed);
        let pal2 = PaletteHarmonizer::generate(HarmonyMode::Analogous, &seed);
        assert_eq!(pal1, pal2);
        assert_eq!(pal1.len(), 4);
    }
}
