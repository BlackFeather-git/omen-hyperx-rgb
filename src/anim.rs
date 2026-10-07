use crate::color::Color;
use crate::config::{load_all_user_presets, UserPresetValue};

pub const ANIM_PRESETS: &[&str] = &[
    "violet-wave",
    "neon-stream",
    "center-ripple",
    "breathe-violet",
    "breathe-fuchsia",
    "solar-flare",
    "heartbeat",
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
        "solar-flare" => {
            let c1 = Color::from_hex("FFB000").unwrap(); // Molten Amber-Gold
            let c2 = Color::from_hex("240600").unwrap(); // Basalt Ember Dark
            let raw = (t.sin() + 1.0) / 2.0;
            let factor = (0.02 + 0.98 * raw).powf(2.2);
            let c = Color::lerp(c2, c1, factor).to_hex();
            return [c.clone(), c.clone(), c.clone(), c];
        }
        "heartbeat" => {
            let systolic = Color::from_hex("FF0033").unwrap(); // Arterial Ruby Red
            let diastolic = Color::from_hex("180006").unwrap(); // Deep Venous Resting Ember
            let phase = (t * 2.5).rem_euclid(std::f64::consts::TAU);
            // EKG cardiac rhythm (lub-dub)
            let p1 = (-((phase - 0.6).powi(2) / 0.04)).exp(); // Systolic primary beat (lub)
            let p2 = 0.65 * (-((phase - 1.3).powi(2) / 0.04)).exp(); // Secondary recoil beat (dub)
            let intensity = (p1 + p2).clamp(0.0, 1.0);
            let factor = (0.02 + 0.98 * intensity).powf(1.6);
            let c = Color::lerp(diastolic, systolic, factor).to_hex();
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
        "neon-stream" => {
            let palette = [
                Color::from_hex("00E5FF").unwrap(), // Electric Cyan
                Color::from_hex("9D4EDD").unwrap(), // Royal Violet
                Color::from_hex("FF007F").unwrap(), // Cyber Magenta
                Color::from_hex("3A0CA3").unwrap(), // Deep Indigo
            ];
            return sample_spatial_palette_wave(&palette, t, true);
        }
        "center-ripple" => {
            let crest = Color::from_hex("00FFFF").unwrap(); // Ice Cyan
            let trough = Color::from_hex("2B0F6B").unwrap(); // Deep Royal Violet
            let mut out = [String::new(), String::new(), String::new(), String::new()];
            for z in 0..4 {
                let dist = (SPATIAL_X[z] - 0.52).abs();
                let wave = ((t * 1.5 - dist * 7.0).sin() + 1.0) / 2.0;
                let factor = wave.powf(2.0);
                out[z] = Color::lerp(trough, crest, factor).to_hex();
            }
            return out;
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
    if let Some(UserPresetValue::Animated {
        anim_type,
        colors,
        speed,
        direction,
        curve,
        color_space,
        floor,
        blend,
        secondary,
        keyframes,
    }) = user_presets.get(name) {
        let raw_spd = speed.unwrap_or(0.06);
        let spd_mult = if raw_spd <= 0.2 { raw_spd / 0.05 } else { raw_spd };
        let scaled_t = t * spd_mult;
        let ltr = direction.as_deref().unwrap_or("ltr").to_lowercase() != "rtl";
        let use_oklch = color_space.as_deref().map(|s| s.eq_ignore_ascii_case("oklch")).unwrap_or(false);

        if anim_type == "wave" {
            if let Some(cols) = colors {
                let palette: Vec<Color> = cols
                    .iter()
                    .filter_map(|s| Color::from_hex(s).ok())
                    .collect();
                if !palette.is_empty() {
                    let primary_colors = sample_spatial_palette_wave_colors(&palette, scaled_t, ltr, curve.as_deref(), use_oklch);

                    if let Some(sec) = secondary {
                        let sec_colors: Vec<Color> = sec.colors
                            .iter()
                            .filter_map(|s| Color::from_hex(s).ok())
                            .collect();
                        if !sec_colors.is_empty() {
                            let sec_speed_mult = sec.speed_multiplier.unwrap_or(1.0);
                            let sec_t = scaled_t * sec_speed_mult;
                            let sec_ltr = sec.direction.as_deref().unwrap_or("rtl").to_lowercase() != "rtl";
                            let sec_curve = sec.curve.as_deref();
                            let sec_opacity = sec.opacity.unwrap_or(0.5).clamp(0.0, 1.0);
                            let sec_frame = sample_spatial_palette_wave_colors(&sec_colors, sec_t, sec_ltr, sec_curve, use_oklch);

                            let is_additive = blend.as_deref().map(|b| b.eq_ignore_ascii_case("add")).unwrap_or(false);
                            let mut out = [String::new(), String::new(), String::new(), String::new()];
                            for z in 0..4 {
                                let c = if is_additive {
                                    Color::new(
                                        (primary_colors[z].r as f64 + sec_frame[z].r as f64 * sec_opacity).min(255.0) as u8,
                                        (primary_colors[z].g as f64 + sec_frame[z].g as f64 * sec_opacity).min(255.0) as u8,
                                        (primary_colors[z].b as f64 + sec_frame[z].b as f64 * sec_opacity).min(255.0) as u8,
                                    )
                                } else if use_oklch {
                                    Color::lerp_oklch(primary_colors[z], sec_frame[z], sec_opacity)
                                } else {
                                    Color::lerp(primary_colors[z], sec_frame[z], sec_opacity)
                                };
                                out[z] = c.to_hex();
                            }
                            return out;
                        }
                    }

                    return [
                        primary_colors[0].to_hex(),
                        primary_colors[1].to_hex(),
                        primary_colors[2].to_hex(),
                        primary_colors[3].to_hex(),
                    ];
                }
            }
        } else if anim_type == "sequence" || anim_type == "keyframes" || anim_type == "keyframe" {
            if let Some(kfs) = keyframes {
                if !kfs.is_empty() {
                    return sample_keyframe_sequence_ex(kfs, scaled_t, curve.as_deref().unwrap_or("cubic"), use_oklch);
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
            let cutoff_floor = floor.unwrap_or(0.08).clamp(0.02, 0.50);
            if let Some(cols) = colors {
                if cols.len() == 2 {
                    let c1 = Color::from_hex(&cols[0]).unwrap_or(Color::new(255, 255, 255));
                    let c2 = Color::from_hex(&cols[1]).unwrap_or(Color::new(0, 0, 0));
                    let raw = (scaled_t.sin() + 1.0) / 2.0;
                    // Stevens' law with anti-cutoff luminance floor so LEDs never drop below driver threshold
                    let factor = (cutoff_floor + (1.0 - cutoff_floor) * raw).powf(2.0);
                    let c = if use_oklch {
                        Color::lerp_oklch(c2, c1, factor).to_hex()
                    } else {
                        Color::lerp(c2, c1, factor).to_hex()
                    };
                    return [c.clone(), c.clone(), c.clone(), c];
                } else if cols.len() > 2 {
                    let palette: Vec<Color> = cols.iter().filter_map(|s| Color::from_hex(s).ok()).collect();
                    if palette.len() >= 2 {
                        // Single breath cycle period is 2*PI radians
                        let cycle_prog = scaled_t / std::f64::consts::TAU;
                        let k = cycle_prog.floor() as usize;
                        let phase = scaled_t.rem_euclid(std::f64::consts::TAU);

                        // Smooth cosine wave: 0.0 at trough (phase = 0), 1.0 at peak (phase = PI)
                        let raw = (1.0 - phase.cos()) / 2.0;
                        // Anti-cutoff luminance floor: LEDs stay gently illuminated, never snapping off
                        let factor = cutoff_floor + (1.0 - cutoff_floor) * raw.powf(2.0);

                        // Color selection:
                        // From phase 0 to PI (rising): 100% current palette color k
                        // From phase PI to 2*PI (descending into trough): morph from color k to color k+1
                        let c_curr = palette[k % palette.len()];
                        let c_next = palette[(k + 1) % palette.len()];
                        let morph_frac = if phase > std::f64::consts::PI {
                            let u = (phase - std::f64::consts::PI) / std::f64::consts::PI;
                            // Smoothstep Hermite bezier morph during descent
                            u * u * (3.0 - 2.0 * u)
                        } else {
                            0.0
                        };
                        let target_col = if use_oklch {
                            Color::lerp_oklch(c_curr, c_next, morph_frac)
                        } else {
                            Color::lerp(c_curr, c_next, morph_frac)
                        };
                        let c = target_col.scale(factor).to_hex();
                        return [c.clone(), c.clone(), c.clone(), c];
                    }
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

    // Default fallback to midnight-violet
    [
        "E0B3FF".to_string(),
        "B36BFF".to_string(),
        "6A2CFF".to_string(),
        "2B0F6B".to_string(),
    ]
}

// Easing Curve Interpolator (Hermite Bezier, Damped Spring Oscillator, Stevens' Power Law, Bounce)
pub fn apply_easing(u: f64, ease: &str) -> f64 {
    let u = u.clamp(0.0, 1.0);
    match ease.to_lowercase().as_str() {
        "linear" => u,
        "cubic" | "bezier" | "smoothstep" | "in-out" => {
            // Smoothstep Hermite cubic bezier: S(u) = 3u^2 - 2u^3
            u * u * (3.0 - 2.0 * u)
        }
        "sine" | "in-out-sine" => {
            (1.0 - (u * std::f64::consts::PI).cos()) / 2.0
        }
        "spring" | "elastic" | "overshoot" => {
            // Damped harmonic oscillator with spring settling
            let decay = (-5.5 * u).exp();
            (1.0 - decay * (u * std::f64::consts::PI * 3.0).cos()).clamp(0.0, 1.0)
        }
        "power" | "expo" | "gamma" => {
            // Stevens' power law gamma (2.2)
            u.powf(2.2)
        }
        "steep" => {
            if u < 0.5 { 4.0 * u * u * u } else { 1.0 - (-2.0 * u + 2.0).powi(3) / 2.0 }
        }
        "bounce" => {
            let n1 = 7.5625;
            let d1 = 2.75;
            if u < 1.0 / d1 {
                n1 * u * u
            } else if u < 2.0 / d1 {
                let u2 = u - 1.5 / d1;
                n1 * u2 * u2 + 0.75
            } else if u < 2.5 / d1 {
                let u2 = u - 2.25 / d1;
                n1 * u2 * u2 + 0.9375
            } else {
                let u2 = u - 2.625 / d1;
                n1 * u2 * u2 + 0.984375
            }
        }
        _ => u * u * (3.0 - 2.0 * u), // Default smooth cubic
    }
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

// Spatial Multi-Color Continuous Wave (Default Linear or Curved)
pub fn sample_spatial_palette_wave(palette: &[Color], t: f64, ltr: bool) -> [String; 4] {
    sample_spatial_palette_wave_curved(palette, t, ltr, None)
}

pub fn sample_spatial_palette_wave_curved(palette: &[Color], t: f64, ltr: bool, curve: Option<&str>) -> [String; 4] {
    let colors = sample_spatial_palette_wave_colors(palette, t, ltr, curve, false);
    [
        colors[0].to_hex(),
        colors[1].to_hex(),
        colors[2].to_hex(),
        colors[3].to_hex(),
    ]
}

pub fn sample_spatial_palette_wave_colors(
    palette: &[Color],
    t: f64,
    ltr: bool,
    curve: Option<&str>,
    use_oklch: bool,
) -> [Color; 4] {
    let n = palette.len() as f64;
    let mut out = [Color::new(0, 0, 0); 4];
    for z in 0..4 {
        let x = if ltr { SPATIAL_X[z] } else { 1.0 - SPATIAL_X[z] };
        let pos = (t - x * (n * 0.75)).rem_euclid(n);
        let i0 = pos.floor() as usize % palette.len();
        let i1 = (i0 + 1) % palette.len();
        let raw_frac = pos - pos.floor();
        let frac = if let Some(c) = curve {
            apply_easing(raw_frac, c)
        } else {
            raw_frac
        };
        let c = if use_oklch {
            Color::lerp_oklch(palette[i0], palette[i1], frac)
        } else {
            Color::lerp(palette[i0], palette[i1], frac)
        };
        out[z] = c;
    }
    out
}

// Arbitrary Keyframe Timed Sequence Engine
#[allow(dead_code)]
pub fn sample_keyframe_sequence(keyframes: &[crate::config::Keyframe], t: f64, default_curve: &str) -> [String; 4] {
    sample_keyframe_sequence_ex(keyframes, t, default_curve, false)
}

pub fn sample_keyframe_sequence_ex(
    keyframes: &[crate::config::Keyframe],
    t: f64,
    default_curve: &str,
    use_oklch: bool,
) -> [String; 4] {
    if keyframes.is_empty() {
        return ["E0B3FF".to_string(), "B36BFF".to_string(), "6A2CFF".to_string(), "2B0F6B".to_string()];
    }

    if keyframes.len() == 1 {
        let kf = &keyframes[0];
        let mut out = [String::new(), String::new(), String::new(), String::new()];
        for z in 0..4 {
            out[z] = kf.zones.get(z).or_else(|| kf.zones.first()).cloned().unwrap_or_else(|| "000000".to_string());
        }
        return out;
    }

    let mut sorted = keyframes.to_vec();
    sorted.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));

    let count = sorted.len();
    let p = t.rem_euclid(1.0);

    let (idx_a, idx_b, wrap_b) = if p < sorted[0].at {
        (count - 1, 0, true)
    } else if p >= sorted[count - 1].at {
        (count - 1, 0, true)
    } else {
        let mut found = (0, 1, false);
        for i in 0..count - 1 {
            if p >= sorted[i].at && p < sorted[i + 1].at {
                found = (i, i + 1, false);
                break;
            }
        }
        found
    };

    let kf_a = &sorted[idx_a];
    let kf_b = &sorted[idx_b];

    let t_a = kf_a.at;
    let t_b = if wrap_b {
        if p < sorted[0].at {
            kf_b.at
        } else {
            kf_b.at + 1.0
        }
    } else {
        kf_b.at
    };

    let span = if wrap_b && p < sorted[0].at {
        let actual_t_a = kf_a.at - 1.0;
        let diff = t_b - actual_t_a;
        if diff <= 0.0001 { 1.0 } else { diff }
    } else {
        let diff = t_b - t_a;
        if diff <= 0.0001 { 1.0 } else { diff }
    };

    let local_p = if wrap_b && p < sorted[0].at {
        (p - (kf_a.at - 1.0)) / span
    } else {
        (p - t_a) / span
    };

    let ease_name = kf_a.ease.as_deref().unwrap_or(default_curve);
    let factor = apply_easing(local_p, ease_name);

    let mut out = [String::new(), String::new(), String::new(), String::new()];
    for z in 0..4 {
        let hex_a = kf_a.zones.get(z).or_else(|| kf_a.zones.first()).map(|s| s.as_str()).unwrap_or("000000");
        let hex_b = kf_b.zones.get(z).or_else(|| kf_b.zones.first()).map(|s| s.as_str()).unwrap_or("000000");

        let col_a = Color::from_hex(hex_a).unwrap_or(Color::new(0, 0, 0));
        let col_b = Color::from_hex(hex_b).unwrap_or(Color::new(0, 0, 0));

        let c = if use_oklch {
            Color::lerp_oklch(col_a, col_b, factor)
        } else {
            Color::lerp(col_a, col_b, factor)
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_all_anim_presets_produce_valid_colors() {
        for preset in ANIM_PRESETS {
            for &t in &[0.0, 0.5, 1.5, 3.14159, 6.28318] {
                let frame = get_anim_frame(preset, t);
                for (z, hex) in frame.iter().enumerate() {
                    assert_eq!(
                        hex.len(),
                        6,
                        "Preset '{}' zone {} generated invalid hex length: '{}'",
                        preset,
                        z,
                        hex
                    );
                    assert!(
                        Color::from_hex(hex).is_ok(),
                        "Preset '{}' zone {} failed hex parsing: '{}'",
                        preset,
                        z,
                        hex
                    );
                }
            }
        }
    }

    #[test]
    fn test_heartbeat_bounds() {
        for &t in &[0.0, 0.24, 0.52, 1.0, 2.0, 4.0] {
            let frame = get_anim_frame("heartbeat", t);
            for hex in &frame {
                let col = Color::from_hex(hex).unwrap();
                // Red channel should be dominant in heartbeat
                assert!(col.r >= col.g, "Heartbeat Red should exceed Green: {:?}", col);
                assert!(col.r >= col.b, "Heartbeat Red should exceed Blue: {:?}", col);
            }
        }
    }

    #[test]
    fn test_center_ripple_spatial_offsets() {
        let frame = get_anim_frame("center-ripple", 0.0);
        assert_eq!(frame.len(), 4);
        for hex in &frame {
            assert!(Color::from_hex(hex).is_ok());
        }
    }

    #[test]
    fn test_apply_easing_endpoints() {
        let curves = ["linear", "cubic", "bezier", "sine", "spring", "power", "steep", "bounce"];
        for c in curves {
            let start = apply_easing(0.0, c);
            let end = apply_easing(1.0, c);
            assert!(start >= -0.01 && start <= 0.05, "Curve {} start out of range: {}", c, start);
            assert!((end - 1.0).abs() <= 0.05, "Curve {} end out of range: {}", c, end);
        }
    }

    #[test]
    fn test_sample_keyframe_sequence() {
        let kfs = vec![
            crate::config::Keyframe {
                at: 0.0,
                zones: vec!["FF0000".to_string(), "00FF00".to_string(), "0000FF".to_string(), "FFFFFF".to_string()],
                ease: Some("linear".to_string()),
            },
            crate::config::Keyframe {
                at: 0.5,
                zones: vec!["000000".to_string(), "000000".to_string(), "000000".to_string(), "000000".to_string()],
                ease: Some("linear".to_string()),
            },
            crate::config::Keyframe {
                at: 1.0,
                zones: vec!["FF0000".to_string(), "00FF00".to_string(), "0000FF".to_string(), "FFFFFF".to_string()],
                ease: Some("linear".to_string()),
            },
        ];

        let frame_start = sample_keyframe_sequence(&kfs, 0.0, "linear");
        assert_eq!(frame_start[0], "FF0000");

        let frame_mid = sample_keyframe_sequence(&kfs, 0.5, "linear");
        assert_eq!(frame_mid[0], "000000");

        let frame_quarter = sample_keyframe_sequence(&kfs, 0.25, "linear");
        let col = Color::from_hex(&frame_quarter[0]).unwrap();
        // Midpoint between 255 and 0 is ~127
        assert!(col.r >= 120 && col.r <= 135);
    }

    #[test]
    fn test_curved_wave_arbitrary_n_colors() {
        let palette = vec![
            Color::from_hex("FF0000").unwrap(),
            Color::from_hex("FF7700").unwrap(),
            Color::from_hex("FFFF00").unwrap(),
            Color::from_hex("00FF00").unwrap(),
            Color::from_hex("00FFFF").unwrap(),
            Color::from_hex("0000FF").unwrap(),
            Color::from_hex("8800FF").unwrap(),
        ];
        let frame = sample_spatial_palette_wave_curved(&palette, 1.25, true, Some("cubic"));
        for hex in &frame {
            assert_eq!(hex.len(), 6);
            assert!(Color::from_hex(hex).is_ok());
        }
    }

    #[test]
    fn test_breathe_multi_color_anti_cutoff_floor() {
        // Test nebula-drift through all phases of 2*PI to verify it NEVER drops to 000000
        for step in 0..100 {
            let t = (step as f64) * 0.1;
            let frame = get_anim_frame("nebula-drift", t);
            for hex in &frame {
                assert_ne!(hex, "000000", "Multi-color breathe must never blackout to 000000 at t={}", t);
                let col = Color::from_hex(hex).unwrap();
                let luminance = col.r as u32 + col.g as u32 + col.b as u32;
                assert!(luminance >= 10, "Luminance too low: {} at t={}", luminance, t);
            }
        }
    }

    #[test]
    fn test_oklch_spatial_wave_colors() {
        let palette = vec![
            Color::from_hex("6A2CFF").unwrap(),
            Color::from_hex("00E5FF").unwrap(),
        ];
        let frame = sample_spatial_palette_wave_colors(&palette, 0.5, true, Some("cubic"), true);
        for col in &frame {
            assert!(col.r > 0 || col.g > 0 || col.b > 0);
            let hex = col.to_hex();
            assert_eq!(hex.len(), 6);
        }
    }

    #[test]
    fn test_oklch_keyframe_sequence() {
        let kfs = vec![
            crate::config::Keyframe {
                at: 0.0,
                zones: vec!["6A2CFF".to_string(), "6A2CFF".to_string(), "6A2CFF".to_string(), "6A2CFF".to_string()],
                ease: Some("cubic".to_string()),
            },
            crate::config::Keyframe {
                at: 1.0,
                zones: vec!["00E5FF".to_string(), "00E5FF".to_string(), "00E5FF".to_string(), "00E5FF".to_string()],
                ease: Some("cubic".to_string()),
            },
        ];
        let frame = sample_keyframe_sequence_ex(&kfs, 0.5, "cubic", true);
        for hex in &frame {
            assert_eq!(hex.len(), 6);
            let col = Color::from_hex(hex).unwrap();
            let (_, c, _) = col.to_oklch();
            assert!(c > 0.05, "OKLCH chroma should stay vibrant in keyframe transition");
        }
    }

    #[test]
    fn test_dual_wave_blending() {
        let p_primary = vec![Color::from_hex("6A2CFF").unwrap(), Color::from_hex("00E5FF").unwrap()];
        let p_secondary = vec![Color::from_hex("FF007F").unwrap(), Color::from_hex("00FFCC").unwrap()];

        let primary_colors = sample_spatial_palette_wave_colors(&p_primary, 0.5, true, Some("cubic"), true);
        let sec_frame = sample_spatial_palette_wave_colors(&p_secondary, 0.5, false, Some("sine"), true);

        for z in 0..4 {
            let blended = Color::lerp_oklch(primary_colors[z], sec_frame[z], 0.35);
            let hex = blended.to_hex();
            assert_eq!(hex.len(), 6);
            assert!(Color::from_hex(&hex).is_ok());
        }
    }
}


