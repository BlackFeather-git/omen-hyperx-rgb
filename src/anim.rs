use std::collections::HashMap;
use std::fs;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use crate::color::Color;
use crate::config::{load_all_user_presets, presets_file_path, Keyframe, UserPresetValue};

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

const DEFAULT_FALLBACK_COLORS: [Color; 4] = [
    Color::new(0xE0, 0xB3, 0xFF),
    Color::new(0xB3, 0x6B, 0xFF),
    Color::new(0x6A, 0x2C, 0xFF),
    Color::new(0x2B, 0x0F, 0x6B),
];

/// Hot-reloading in-memory cache for `presets.json` so 30 FPS animations never hammer disk I/O.
struct PresetCache {
    presets: HashMap<String, UserPresetValue>,
    last_checked: Instant,
    last_mtime: Option<SystemTime>,
}

static PRESET_CACHE: Mutex<Option<PresetCache>> = Mutex::new(None);
const CACHE_STAT_INTERVAL: Duration = Duration::from_millis(500);

fn with_cached_preset<F, R>(name: &str, f: F) -> Option<R>
where
    F: FnOnce(&UserPresetValue) -> R,
{
    let now = Instant::now();
    if let Ok(mut guard) = PRESET_CACHE.lock() {
        let need_reload = match guard.as_ref() {
            None => true,
            Some(cache) => {
                if now.duration_since(cache.last_checked) >= CACHE_STAT_INTERVAL {
                    let current_mtime = fs::metadata(presets_file_path())
                        .and_then(|m| m.modified())
                        .ok();
                    current_mtime != cache.last_mtime
                } else {
                    false
                }
            }
        };

        if need_reload {
            let current_mtime = fs::metadata(presets_file_path())
                .and_then(|m| m.modified())
                .ok();
            let loaded = load_all_user_presets();
            *guard = Some(PresetCache {
                presets: loaded,
                last_checked: now,
                last_mtime: current_mtime,
            });
        } else if let Some(cache) = guard.as_mut() {
            if now.duration_since(cache.last_checked) >= CACHE_STAT_INTERVAL {
                cache.last_checked = now;
            }
        }

        return guard
            .as_ref()
            .and_then(|cache| cache.presets.get(name))
            .map(f);
    }

    // Fallback if mutex poisoned
    let presets = load_all_user_presets();
    presets.get(name).map(f)
}

#[inline]
fn colors_to_hex_array(cols: [Color; 4]) -> [String; 4] {
    [
        cols[0].to_hex(),
        cols[1].to_hex(),
        cols[2].to_hex(),
        cols[3].to_hex(),
    ]
}

#[inline]
fn apply_luminance_floor(col: Color, floor: f64) -> Color {
    let f = floor.clamp(0.0, 0.50);
    if f <= 0.0 {
        return col;
    }
    let min_channel = (f * 180.0).round() as u8;
    let max_c = col.r.max(col.g).max(col.b);
    if max_c >= min_channel || max_c == 0 {
        return col;
    }
    let scale = (min_channel as f64) / (max_c as f64);
    Color::new(
        ((col.r as f64) * scale).round().min(255.0) as u8,
        ((col.g as f64) * scale).round().min(255.0) as u8,
        ((col.b as f64) * scale).round().min(255.0) as u8,
    )
}

/// Zero-allocation `[Color; 4]` frame evaluator for direct hardware commits via `write_zones_atomic`.
pub fn get_anim_frame_colors(name: &str, t: f64) -> [Color; 4] {
    // 1. Check Builtin Animations (const Color literals avoid runtime hex parsing)
    match name {
        "breathe-violet" => {
            let c1 = Color::new(0x6A, 0x2C, 0xFF);
            let c2 = Color::new(0x0D, 0x0B, 0x1F);
            let raw = (t.sin() + 1.0) * 0.5;
            let factor = (0.02 + 0.98 * raw).powi(2);
            let c = Color::lerp_oklch(c2, c1, factor);
            return [c, c, c, c];
        }
        "breathe-fuchsia" => {
            let c1 = Color::new(0xDB, 0x1F, 0xFF);
            let c2 = Color::new(0x70, 0x30, 0xEF);
            let raw = (t.sin() + 1.0) * 0.5;
            let factor = (0.02 + 0.98 * raw).powi(2);
            let c = Color::lerp_oklch(c2, c1, factor);
            return [c, c, c, c];
        }
        "solar-flare" => {
            let c1 = Color::new(0xFF, 0xB0, 0x00); // Molten Amber-Gold
            let c2 = Color::new(0x24, 0x06, 0x00); // Basalt Ember Dark
            let raw = (t.sin() + 1.0) * 0.5;
            let factor = (0.02 + 0.98 * raw).powf(2.2);
            let c = Color::lerp(c2, c1, factor);
            return [c, c, c, c];
        }
        "heartbeat" => {
            let systolic = Color::new(0xFF, 0x00, 0x33);  // Arterial Ruby Red
            let diastolic = Color::new(0x18, 0x00, 0x06); // Deep Venous Resting Ember
            let phase = (t * 2.5).rem_euclid(std::f64::consts::TAU);
            let p1 = (-((phase - 0.6).powi(2) / 0.04)).exp();
            let p2 = 0.65 * (-((phase - 1.3).powi(2) / 0.04)).exp();
            let intensity = (p1 + p2).clamp(0.0, 1.0);
            let factor = (0.02 + 0.98 * intensity).powf(1.6);
            let c = Color::lerp(diastolic, systolic, factor);
            return [c, c, c, c];
        }
        "knight-rider" => {
            let lead = Color::new(0xFF, 0x00, 0x00);
            let trail = Color::new(0x14, 0x00, 0x00);
            return sample_ping_pong_wave_colors(lead, trail, t, false);
        }
        "ping-pong" => {
            let lead = Color::new(0x00, 0xE5, 0xFF);
            let trail = Color::new(0x09, 0x08, 0x20);
            return sample_ping_pong_wave_colors(lead, trail, t, true);
        }
        "violet-wave" => {
            let palette = [
                Color::new(0xE0, 0xB3, 0xFF),
                Color::new(0xB3, 0x6B, 0xFF),
                Color::new(0x6A, 0x2C, 0xFF),
                Color::new(0x2B, 0x0F, 0x6B),
            ];
            return sample_spatial_palette_wave_colors(&palette, t, true, None, true);
        }
        "neon-stream" => {
            let palette = [
                Color::new(0x00, 0xE5, 0xFF), // Electric Cyan
                Color::new(0x9D, 0x4E, 0xDD), // Royal Violet
                Color::new(0xFF, 0x00, 0x7F), // Cyber Magenta
                Color::new(0x3A, 0x0C, 0xA3), // Deep Indigo
            ];
            return sample_spatial_palette_wave_colors(&palette, t, true, None, true);
        }
        "center-ripple" => {
            let crest = Color::new(0x00, 0xFF, 0xFF);  // Ice Cyan
            let trough = Color::new(0x2B, 0x0F, 0x6B); // Deep Royal Violet
            let mut out = [Color::BLACK; 4];
            for z in 0..4 {
                let dist = (SPATIAL_X[z] - 0.52).abs();
                let wave = ((t * 1.5 - dist * 7.0).sin() + 1.0) * 0.5;
                let factor = wave.powi(2);
                out[z] = Color::lerp_oklch(trough, crest, factor);
            }
            return out;
        }
        "cyber-wave" => {
            let c1 = Color::new(0x00, 0xFF, 0xFF);
            let c2 = Color::new(0xFF, 0x00, 0x7F);
            return sample_two_color_spatial_wave_colors(c1, c2, t, true, false);
        }
        "matrix-rain" => {
            let c1 = Color::new(0x00, 0xFF, 0x33);
            let c2 = Color::new(0x00, 0x22, 0x00);
            return sample_two_color_spatial_wave_colors(c1, c2, t, true, false);
        }
        "fire-pulse" => {
            let palette = [
                Color::new(0xFF, 0xF0, 0xA0),
                Color::new(0xFF, 0xCC, 0x00),
                Color::new(0xFF, 0x55, 0x00),
                Color::new(0xCC, 0x00, 0x00),
            ];
            return sample_spatial_palette_wave_colors(&palette, t, true, None, false);
        }
        "aurora" => {
            let palette = [
                Color::new(0x50, 0xFA, 0x7B),
                Color::new(0x8B, 0xE9, 0xFD),
                Color::new(0xBD, 0x93, 0xF9),
                Color::new(0x6A, 0x2C, 0xFF),
            ];
            return sample_spatial_palette_wave_colors(&palette, t, true, None, true);
        }
        "rainbow-wave" => {
            let mut out = [Color::BLACK; 4];
            for z in 0..4 {
                let x = SPATIAL_X[z];
                let h = ((t - x * 1.5) * 60.0).rem_euclid(360.0);
                out[z] = Color::hsv_to_rgb(h, 1.0, 1.0);
            }
            return out;
        }
        _ => {}
    }

    // 2. Check User-defined animations via mtime-cached presets.json
    if let Some(Some(frame)) = with_cached_preset(name, |preset| evaluate_user_preset(preset, t)) {
        return frame;
    }

    DEFAULT_FALLBACK_COLORS
}

pub fn get_anim_frame(name: &str, t: f64) -> [String; 4] {
    colors_to_hex_array(get_anim_frame_colors(name, t))
}

fn evaluate_user_preset(preset: &UserPresetValue, t: f64) -> Option<[Color; 4]> {
    let UserPresetValue::Animated {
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
    } = preset
    else {
        return None;
    };

    let raw_spd = speed.unwrap_or(0.06);
    let spd_mult = if raw_spd <= 0.2 { raw_spd / 0.05 } else { raw_spd };
    let scaled_t = t * spd_mult;
    let ltr = !direction
        .as_deref()
        .unwrap_or("ltr")
        .eq_ignore_ascii_case("rtl");
    let use_oklch = color_space
        .as_deref()
        .map(|s| s.eq_ignore_ascii_case("oklch"))
        .unwrap_or(false);
    let kind = anim_type.as_str();

    if kind.eq_ignore_ascii_case("wave") {
        let cols = colors.as_ref()?;
        let palette: Vec<Color> = cols.iter().filter_map(|s| Color::from_hex(s).ok()).collect();
        if palette.is_empty() {
            return None;
        }

        let mut out =
            sample_spatial_palette_wave_colors(&palette, scaled_t, ltr, curve.as_deref(), use_oklch);

        if let Some(sec) = secondary {
            let sec_colors: Vec<Color> = sec
                .colors
                .iter()
                .filter_map(|s| Color::from_hex(s).ok())
                .collect();
            if !sec_colors.is_empty() {
                let sec_speed_mult = sec.speed_multiplier.unwrap_or(1.0);
                let sec_t = scaled_t * sec_speed_mult;
                let sec_ltr = !sec
                    .direction
                    .as_deref()
                    .unwrap_or("rtl")
                    .eq_ignore_ascii_case("rtl");
                let sec_curve = sec.curve.as_deref();
                let sec_opacity = sec.opacity.unwrap_or(0.5).clamp(0.0, 1.0);
                let sec_frame = sample_spatial_palette_wave_colors(
                    &sec_colors,
                    sec_t,
                    sec_ltr,
                    sec_curve,
                    use_oklch,
                );

                let is_additive = blend
                    .as_deref()
                    .map(|b| b.eq_ignore_ascii_case("add"))
                    .unwrap_or(false);

                for z in 0..4 {
                    out[z] = if is_additive {
                        Color::new(
                            (out[z].r as f64 + sec_frame[z].r as f64 * sec_opacity)
                                .round()
                                .min(255.0) as u8,
                            (out[z].g as f64 + sec_frame[z].g as f64 * sec_opacity)
                                .round()
                                .min(255.0) as u8,
                            (out[z].b as f64 + sec_frame[z].b as f64 * sec_opacity)
                                .round()
                                .min(255.0) as u8,
                        )
                    } else if use_oklch {
                        Color::lerp_oklch(out[z], sec_frame[z], sec_opacity)
                    } else {
                        Color::lerp(out[z], sec_frame[z], sec_opacity)
                    };
                }
            }
        }

        // Honor optional `floor` on wave animations so dark troughs never snap LEDs off
        if let Some(fl) = floor {
            for col in &mut out {
                *col = apply_luminance_floor(*col, *fl);
            }
        }

        return Some(out);
    }

    if kind.eq_ignore_ascii_case("sequence")
        || kind.eq_ignore_ascii_case("keyframes")
        || kind.eq_ignore_ascii_case("keyframe")
    {
        let kfs = keyframes.as_ref()?;
        if !kfs.is_empty() {
            return Some(sample_keyframe_sequence_colors(
                kfs,
                scaled_t,
                curve.as_deref().unwrap_or("cubic"),
                use_oklch,
            ));
        }
        return None;
    }

    if kind.eq_ignore_ascii_case("pingpong") || kind.eq_ignore_ascii_case("knightrider") {
        let cols = colors.as_ref()?;
        if cols.len() >= 2 {
            let c1 = Color::from_hex(&cols[0]).unwrap_or(Color::new(255, 0, 0));
            let c2 = Color::from_hex(&cols[1]).unwrap_or(Color::BLACK);
            return Some(sample_ping_pong_wave_colors(c1, c2, scaled_t, use_oklch));
        }
        return None;
    }

    if kind.eq_ignore_ascii_case("breathe") {
        let cutoff_floor = floor.unwrap_or(0.08).clamp(0.02, 0.50);
        let cols = colors.as_ref()?;
        if cols.len() == 2 {
            let c1 = Color::from_hex(&cols[0]).unwrap_or(Color::WHITE);
            let c2 = Color::from_hex(&cols[1]).unwrap_or(Color::BLACK);
            let raw = (scaled_t.sin() + 1.0) * 0.5;
            let factor = (cutoff_floor + (1.0 - cutoff_floor) * raw).powi(2);
            let c = if use_oklch {
                Color::lerp_oklch(c2, c1, factor)
            } else {
                Color::lerp(c2, c1, factor)
            };
            return Some([c, c, c, c]);
        } else if cols.len() > 2 {
            let palette: Vec<Color> = cols.iter().filter_map(|s| Color::from_hex(s).ok()).collect();
            if palette.len() >= 2 {
                let cycle_prog = scaled_t / std::f64::consts::TAU;
                let k = cycle_prog.rem_euclid(palette.len() as f64).floor() as usize;
                let phase = scaled_t.rem_euclid(std::f64::consts::TAU);

                let raw = (1.0 - phase.cos()) * 0.5;
                let factor = cutoff_floor + (1.0 - cutoff_floor) * raw.powi(2);

                let c_curr = palette[k % palette.len()];
                let c_next = palette[(k + 1) % palette.len()];
                let morph_frac = if phase > std::f64::consts::PI {
                    let u = (phase - std::f64::consts::PI) / std::f64::consts::PI;
                    u * u * (3.0 - 2.0 * u)
                } else {
                    0.0
                };
                let target_col = if use_oklch {
                    Color::lerp_oklch(c_curr, c_next, morph_frac)
                } else {
                    Color::lerp(c_curr, c_next, morph_frac)
                };
                let c = target_col.scale(factor);
                return Some([c, c, c, c]);
            }
        }
        return None;
    }

    if kind.eq_ignore_ascii_case("rainbow") {
        let mut out = [Color::BLACK; 4];
        for z in 0..4 {
            let x = if ltr { SPATIAL_X[z] } else { 1.0 - SPATIAL_X[z] };
            let h = ((scaled_t - x * 1.5) * 60.0).rem_euclid(360.0);
            out[z] = Color::hsv_to_rgb(h, 1.0, 1.0);
        }
        return Some(out);
    }

    None
}

/// Easing Curve Interpolator (Hermite Bezier, True Damped Spring, Stevens' Power Law, Steep, Bounce)
pub fn apply_easing(u: f64, ease: &str) -> f64 {
    let u = u.clamp(0.0, 1.0);
    if ease.eq_ignore_ascii_case("linear") {
        return u;
    }
    if ease.eq_ignore_ascii_case("cubic")
        || ease.eq_ignore_ascii_case("bezier")
        || ease.eq_ignore_ascii_case("smoothstep")
        || ease.eq_ignore_ascii_case("in-out")
    {
        return u * u * (3.0 - 2.0 * u);
    }
    if ease.eq_ignore_ascii_case("sine") || ease.eq_ignore_ascii_case("in-out-sine") {
        return (1.0 - (u * std::f64::consts::PI).cos()) * 0.5;
    }
    if ease.eq_ignore_ascii_case("spring")
        || ease.eq_ignore_ascii_case("elastic")
        || ease.eq_ignore_ascii_case("overshoot")
    {
        // Normalized underdamped harmonic spring: snaps rapidly to 1.0, recoils subtly,
        // and settles cleanly at 1.0 without flat-clipping the oscillation wave.
        if u <= 0.0 {
            return 0.0;
        }
        if u >= 1.0 {
            return 1.0;
        }
        let decay = (-5.5 * u).exp();
        let raw = 1.0 - decay * (u * std::f64::consts::PI * 2.5).cos();
        // Compress overshoot above 1.0 smoothly into a visible recoil dip instead of flat clamping
        let shaped = if raw > 1.0 {
            1.0 - (raw - 1.0) * 0.45
        } else {
            raw
        };
        return shaped.clamp(0.0, 1.0);
    }
    if ease.eq_ignore_ascii_case("power")
        || ease.eq_ignore_ascii_case("expo")
        || ease.eq_ignore_ascii_case("gamma")
    {
        return u.powf(2.2);
    }
    if ease.eq_ignore_ascii_case("steep") {
        return if u < 0.5 {
            4.0 * u * u * u
        } else {
            1.0 - (-2.0 * u + 2.0).powi(3) * 0.5
        };
    }
    if ease.eq_ignore_ascii_case("bounce") {
        let n1 = 7.5625;
        let d1 = 2.75;
        return if u < 1.0 / d1 {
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
        };
    }

    u * u * (3.0 - 2.0 * u)
}

#[inline]
pub fn sample_two_color_spatial_wave_colors(
    c1: Color,
    c2: Color,
    t: f64,
    ltr: bool,
    use_oklch: bool,
) -> [Color; 4] {
    let mut out = [Color::BLACK; 4];
    for z in 0..4 {
        let x = if ltr { SPATIAL_X[z] } else { 1.0 - SPATIAL_X[z] };
        let f = (((t - x * 2.0).sin() + 1.0) * 0.5).clamp(0.0, 1.0);
        out[z] = if use_oklch {
            Color::lerp_oklch(c2, c1, f)
        } else {
            Color::lerp(c2, c1, f)
        };
    }
    out
}

#[allow(dead_code)]
pub fn sample_two_color_spatial_wave(c1: Color, c2: Color, t: f64, ltr: bool) -> [String; 4] {
    colors_to_hex_array(sample_two_color_spatial_wave_colors(c1, c2, t, ltr, false))
}

#[allow(dead_code)]
pub fn sample_spatial_palette_wave(palette: &[Color], t: f64, ltr: bool) -> [String; 4] {
    sample_spatial_palette_wave_curved(palette, t, ltr, None)
}

#[allow(dead_code)]
pub fn sample_spatial_palette_wave_curved(
    palette: &[Color],
    t: f64,
    ltr: bool,
    curve: Option<&str>,
) -> [String; 4] {
    colors_to_hex_array(sample_spatial_palette_wave_colors(palette, t, ltr, curve, false))
}

pub fn sample_spatial_palette_wave_colors(
    palette: &[Color],
    t: f64,
    ltr: bool,
    curve: Option<&str>,
    use_oklch: bool,
) -> [Color; 4] {
    if palette.is_empty() {
        return DEFAULT_FALLBACK_COLORS;
    }
    if palette.len() == 1 {
        return [palette[0]; 4];
    }

    let n = palette.len() as f64;
    let mut out = [Color::BLACK; 4];
    for z in 0..4 {
        let x = if ltr { SPATIAL_X[z] } else { 1.0 - SPATIAL_X[z] };
        let pos = (t - x * (n * 0.75)).rem_euclid(n);
        let i0 = pos.floor() as usize % palette.len();
        let i1 = (i0 + 1) % palette.len();
        let raw_frac = pos - pos.floor();
        let frac = match curve {
            Some(c) => apply_easing(raw_frac, c),
            None => raw_frac,
        };
        out[z] = if use_oklch {
            Color::lerp_oklch(palette[i0], palette[i1], frac)
        } else {
            Color::lerp(palette[i0], palette[i1], frac)
        };
    }
    out
}

#[allow(dead_code)]
pub fn sample_keyframe_sequence(
    keyframes: &[Keyframe],
    t: f64,
    default_curve: &str,
) -> [String; 4] {
    sample_keyframe_sequence_ex(keyframes, t, default_curve, false)
}

pub fn sample_keyframe_sequence_colors(
    keyframes: &[Keyframe],
    t: f64,
    default_curve: &str,
    use_oklch: bool,
) -> [Color; 4] {
    if keyframes.is_empty() {
        return DEFAULT_FALLBACK_COLORS;
    }

    if keyframes.len() == 1 {
        let kf = &keyframes[0];
        let mut out = [Color::BLACK; 4];
        for z in 0..4 {
            let hex = kf
                .zones
                .get(z)
                .or_else(|| kf.zones.first())
                .map(|s| s.as_str())
                .unwrap_or("000000");
            out[z] = Color::from_hex(hex).unwrap_or(Color::BLACK);
        }
        return out;
    }

    // Sort references on the stack/vec without cloning String vectors
    let mut refs: Vec<&Keyframe> = keyframes.iter().collect();
    refs.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal));

    let count = refs.len();
    let p = t.rem_euclid(1.0);

    let (idx_a, idx_b, wrap_b) = if p < refs[0].at || p >= refs[count - 1].at {
        (count - 1, 0, true)
    } else {
        let mut found = (0, 1, false);
        for i in 0..count - 1 {
            if p >= refs[i].at && p < refs[i + 1].at {
                found = (i, i + 1, false);
                break;
            }
        }
        found
    };

    let kf_a = refs[idx_a];
    let kf_b = refs[idx_b];

    let (local_p, span_zero) = if wrap_b {
        let start_at = kf_a.at;
        let end_at = kf_b.at + 1.0;
        let span = end_at - start_at;
        if span <= 1e-4 {
            (0.0, true)
        } else {
            let unwrapped_p = if p < refs[0].at { p + 1.0 } else { p };
            ((unwrapped_p - start_at) / span, false)
        }
    } else {
        let span = kf_b.at - kf_a.at;
        if span <= 1e-4 {
            (0.0, true)
        } else {
            ((p - kf_a.at) / span, false)
        }
    };

    let factor = if span_zero {
        0.0
    } else {
        let ease_name = kf_a.ease.as_deref().unwrap_or(default_curve);
        apply_easing(local_p, ease_name)
    };

    let mut out = [Color::BLACK; 4];
    for z in 0..4 {
        let hex_a = kf_a
            .zones
            .get(z)
            .or_else(|| kf_a.zones.first())
            .map(|s| s.as_str())
            .unwrap_or("000000");
        let hex_b = kf_b
            .zones
            .get(z)
            .or_else(|| kf_b.zones.first())
            .map(|s| s.as_str())
            .unwrap_or("000000");

        let col_a = Color::from_hex(hex_a).unwrap_or(Color::BLACK);
        let col_b = Color::from_hex(hex_b).unwrap_or(Color::BLACK);

        out[z] = if use_oklch {
            Color::lerp_oklch(col_a, col_b, factor)
        } else {
            Color::lerp(col_a, col_b, factor)
        };
    }

    out
}

pub fn sample_keyframe_sequence_ex(
    keyframes: &[Keyframe],
    t: f64,
    default_curve: &str,
    use_oklch: bool,
) -> [String; 4] {
    colors_to_hex_array(sample_keyframe_sequence_colors(
        keyframes,
        t,
        default_curve,
        use_oklch,
    ))
}

#[inline]
pub fn sample_ping_pong_wave_colors(
    lead: Color,
    trail: Color,
    t: f64,
    use_oklch: bool,
) -> [Color; 4] {
    let beam_x = (t.sin() + 1.0) * 0.5;
    let mut out = [Color::BLACK; 4];
    for z in 0..4 {
        let x = SPATIAL_X[z];
        let dist = (x - beam_x).abs();
        let intensity = (-dist * dist / 0.08).exp();
        let factor = (0.03 + 0.97 * intensity).powf(1.8).clamp(0.0, 1.0);
        out[z] = if use_oklch {
            Color::lerp_oklch(trail, lead, factor)
        } else {
            Color::lerp(trail, lead, factor)
        };
    }
    out
}

#[allow(dead_code)]
pub fn sample_ping_pong_wave(lead: Color, trail: Color, t: f64) -> [String; 4] {
    colors_to_hex_array(sample_ping_pong_wave_colors(lead, trail, t, false))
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