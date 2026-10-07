use crate::color::Color;
use crate::config::{load_all_user_presets, UserPresetValue};

pub const ANIM_PRESETS: &[&str] = &[
    "violet-wave",
    "breathe-violet",
    "breathe-fuchsia",
    "knight-rider",
    "ping-pong",
    "cyber-wave",
    "matrix-rain",
    "fire-pulse",
    "aurora",
    "rainbow-wave",
];

// Physical X millimeter offsets relative to keyboard width [0.0 .. 1.0]
// WASD is nested inside Left cluster physically:
// Left (Zone 1): 0.10, WASD (Zone 0): 0.18, Center (Zone 2): 0.52, Right (Zone 3): 0.85
pub const SPATIAL_X: [f64; 4] = [0.18, 0.10, 0.52, 0.85];

pub fn get_anim_frame(name: &str, t: f64) -> [String; 4] {
    // 1. Check Builtin Animations
    match name {
        "breathe-violet" => {
            let c1 = Color::from_hex("6A2CFF").unwrap();
            let c2 = Color::from_hex("0D0B1F").unwrap();
            let raw = (t.sin() + 1.0) / 2.0;
            // Stevens' Law Power gamma curve with subtle luminance floor to avoid cut-off
            let factor = (0.02 + 0.98 * raw).powf(2.0);
            let c = Color::lerp(c2, c1, factor).to_hex();
            return [c.clone(), c.clone(), c.clone(), c];
        }
        "breathe-fuchsia" => {
            let c1 = Color::from_hex("DB1FFF").unwrap();
            let c2 = Color::from_hex("7030EF").unwrap();
            let raw = (t.sin() + 1.0) / 2.0;
            let factor = (0.02 + 0.98 * raw).powf(2.0);
            let c = Color::lerp(c2, c1, factor).to_hex();
            return [c.clone(), c.clone(), c.clone(), c];
        }
        "knight-rider" => {
            let lead = Color::from_hex("FF0000").unwrap();  // Pure saturated vibrant scarlet red
            let trail = Color::from_hex("140000").unwrap(); // Pure deep dark crimson ember (0 blue)
            return sample_ping_pong_wave(lead, trail, t);
        }
        "ping-pong" => {
            let lead = Color::from_hex("00E5FF").unwrap();
            let trail = Color::from_hex("090820").unwrap();
            return sample_ping_pong_wave(lead, trail, t);
        }
        "violet-wave" => {
            let palette = [
                Color::from_hex("E0B3FF").unwrap(),
                Color::from_hex("B36BFF").unwrap(),
                Color::from_hex("6A2CFF").unwrap(),
                Color::from_hex("2B0F6B").unwrap(),
            ];
            return sample_spatial_palette_wave(&palette, t, true);
        }
        "cyber-wave" => {
            let c1 = Color::from_hex("00FFFF").unwrap();
            let c2 = Color::from_hex("FF007F").unwrap();
            return sample_two_color_spatial_wave(c1, c2, t, true);
        }
        "matrix-rain" => {
            let c1 = Color::from_hex("00FF33").unwrap();
            let c2 = Color::from_hex("002200").unwrap();
            return sample_two_color_spatial_wave(c1, c2, t, true);
        }
        "fire-pulse" => {
            let palette = [
                Color::from_hex("FFF0A0").unwrap(),
                Color::from_hex("FFCC00").unwrap(),
                Color::from_hex("FF5500").unwrap(),
                Color::from_hex("CC0000").unwrap(),
            ];
            return sample_spatial_palette_wave(&palette, t, true);
        }
        "aurora" => {
            let palette = [
                Color::from_hex("50FA7B").unwrap(),
                Color::from_hex("8BE9FD").unwrap(),
                Color::from_hex("BD93F9").unwrap(),
                Color::from_hex("6A2CFF").unwrap(),
            ];
            return sample_spatial_palette_wave(&palette, t, true);
        }
        "rainbow-wave" => {
            let mut out = [String::new(), String::new(), String::new(), String::new()];
            for z in 0..4 {
                let x = SPATIAL_X[z];
                let h = ((t - x * 1.5) * 60.0).rem_euclid(360.0);
                out[z] = Color::hsv_to_rgb(h, 1.0, 1.0).to_hex();
            }
            return out;
        }
        _ => {}
    }

    // 2. Check User-defined animations in presets.json
    let user_presets = load_all_user_presets();
    if let Some(val) = user_presets.get(name) {
        if let UserPresetValue::Animated { anim_type, colors, speed, direction } = val {
            let raw_spd = speed.unwrap_or(0.06);
            let spd_mult = if raw_spd <= 0.2 { raw_spd / 0.05 } else { raw_spd };
            let scaled_t = t * spd_mult;
            let ltr = direction.as_deref().unwrap_or("ltr").to_lowercase() != "rtl";

            if anim_type == "wave" {
                if let Some(cols) = colors {
                    let palette: Vec<Color> = cols
                        .iter()
                        .filter_map(|s| Color::from_hex(s).ok())
                        .collect();
                    if !palette.is_empty() {
                        return sample_spatial_palette_wave(&palette, scaled_t, ltr);
                    }
                }
            } else if anim_type == "pingpong" || anim_type == "knightrider" {
                if let Some(cols) = colors {
                    if cols.len() >= 2 {
                        let c1 = Color::from_hex(&cols[0]).unwrap_or(Color::new(255, 0, 0));
                        let c2 = Color::from_hex(&cols[1]).unwrap_or(Color::new(0, 0, 0));
                        return sample_ping_pong_wave(c1, c2, scaled_t);
                    }
                }
            } else if anim_type == "breathe" {
                if let Some(cols) = colors {
                    if cols.len() >= 2 {
                        let c1 = Color::from_hex(&cols[0]).unwrap_or(Color::new(255, 255, 255));
                        let c2 = Color::from_hex(&cols[1]).unwrap_or(Color::new(0, 0, 0));
                        let raw = (scaled_t.sin() + 1.0) / 2.0;
                        let factor = (0.02 + 0.98 * raw).powf(2.0);
                        let c = Color::lerp(c2, c1, factor).to_hex();
                        return [c.clone(), c.clone(), c.clone(), c];
                    }
                }
            } else if anim_type == "rainbow" {
                let mut out = [String::new(), String::new(), String::new(), String::new()];
                for z in 0..4 {
                    let x = if ltr { SPATIAL_X[z] } else { 1.0 - SPATIAL_X[z] };
                    let h = ((scaled_t - x * 1.5) * 60.0).rem_euclid(360.0);
                    out[z] = Color::hsv_to_rgb(h, 1.0, 1.0).to_hex();
                }
                return out;
            }
        }
    }

    // Default fallback to midnight-violet
    [
        "E0B3FF".to_string(),
        "B36BFF".to_string(),
        "6A2CFF".to_string(),
        "2B0F6B".to_string(),
    ]
}

// Spatial 2-Color Wave
pub fn sample_two_color_spatial_wave(c1: Color, c2: Color, t: f64, ltr: bool) -> [String; 4] {
    let mut out = [String::new(), String::new(), String::new(), String::new()];
    for z in 0..4 {
        let x = if ltr { SPATIAL_X[z] } else { 1.0 - SPATIAL_X[z] };
        let f = (((t - x * 2.0).sin() + 1.0) / 2.0).clamp(0.0, 1.0);
        out[z] = Color::lerp(c2, c1, f).to_hex();
    }
    out
}

// Spatial Multi-Color Continuous Wave
pub fn sample_spatial_palette_wave(palette: &[Color], t: f64, ltr: bool) -> [String; 4] {
    let n = palette.len() as f64;
    let mut out = [String::new(), String::new(), String::new(), String::new()];
    for z in 0..4 {
        let x = if ltr { SPATIAL_X[z] } else { 1.0 - SPATIAL_X[z] };
        let pos = (t - x * (n * 0.75)).rem_euclid(n);
        let i0 = pos.floor() as usize % palette.len();
        let i1 = (i0 + 1) % palette.len();
        let frac = pos - pos.floor();
        let c = Color::lerp(palette[i0], palette[i1], frac);
        out[z] = c.to_hex();
    }
    out
}

// Ping-Pong / Knight Rider Spatial Oscillating Beam
pub fn sample_ping_pong_wave(lead: Color, trail: Color, t: f64) -> [String; 4] {
    // Oscillating pulse centered at beam_x [0.0 .. 1.0]
    let beam_x = (t.sin() + 1.0) / 2.0;
    let mut out = [String::new(), String::new(), String::new(), String::new()];
    for z in 0..4 {
        let x = SPATIAL_X[z];
        let dist = (x - beam_x).abs();
        // Gaussian proximity falloff
        let intensity = (-dist * dist / 0.08).exp();
        let factor = (0.03 + 0.97 * intensity).powf(1.8).clamp(0.0, 1.0);
        out[z] = Color::lerp(trail, lead, factor).to_hex();
    }
    out
}
