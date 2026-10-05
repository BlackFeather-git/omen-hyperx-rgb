use crate::color::Color;

pub const ANIM_PRESETS: &[&str] = &[
    "violet-wave",
    "breathe-violet",
    "breathe-fuchsia",
    "cyber-wave",
    "matrix-rain",
    "fire-pulse",
    "aurora",
    "rainbow-wave",
];

pub fn get_anim_frame(name: &str, t: f64) -> [String; 4] {
    match name {
        "breathe-violet" => {
            let c1 = Color::from_hex("6A2CFF").unwrap();
            let c2 = Color::from_hex("0D0B1F").unwrap();
            let factor = (t.sin() + 1.0) / 2.0;
            let c = Color::lerp(c2, c1, factor).to_hex();
            [c.clone(), c.clone(), c.clone(), c]
        }
        "breathe-fuchsia" => {
            let c1 = Color::from_hex("DB1FFF").unwrap();
            let c2 = Color::from_hex("7030EF").unwrap();
            let factor = (t.sin() + 1.0) / 2.0;
            let c = Color::lerp(c2, c1, factor).to_hex();
            [c.clone(), c.clone(), c.clone(), c]
        }
        "violet-wave" => {
            let palette = [
                Color::from_hex("E0B3FF").unwrap(),
                Color::from_hex("B36BFF").unwrap(),
                Color::from_hex("6A2CFF").unwrap(),
                Color::from_hex("2B0F6B").unwrap(),
            ];
            sample_palette_wave(&palette, t)
        }
        "cyber-wave" => {
            let c1 = Color::from_hex("00FFFF").unwrap();
            let c2 = Color::from_hex("FF007F").unwrap();
            sample_two_color_wave(c1, c2, t)
        }
        "matrix-rain" => {
            let c1 = Color::from_hex("00FF33").unwrap();
            let c2 = Color::from_hex("002200").unwrap();
            sample_two_color_wave(c1, c2, t)
        }
        "fire-pulse" => {
            let palette = [
                Color::from_hex("FFF0A0").unwrap(),
                Color::from_hex("FFCC00").unwrap(),
                Color::from_hex("FF5500").unwrap(),
                Color::from_hex("CC0000").unwrap(),
            ];
            sample_palette_wave(&palette, t)
        }
        "aurora" => {
            let palette = [
                Color::from_hex("50FA7B").unwrap(),
                Color::from_hex("8BE9FD").unwrap(),
                Color::from_hex("BD93F9").unwrap(),
                Color::from_hex("6A2CFF").unwrap(),
            ];
            sample_palette_wave(&palette, t)
        }
        "rainbow-wave" => {
            let h0 = (t * 60.0).rem_euclid(360.0);
            let h1 = ((t - 0.7) * 60.0).rem_euclid(360.0);
            let h2 = ((t - 1.4) * 60.0).rem_euclid(360.0);
            let h3 = ((t - 2.1) * 60.0).rem_euclid(360.0);
            [
                Color::hsv_to_rgb(h0, 1.0, 1.0).to_hex(),
                Color::hsv_to_rgb(h1, 1.0, 1.0).to_hex(),
                Color::hsv_to_rgb(h2, 1.0, 1.0).to_hex(),
                Color::hsv_to_rgb(h3, 1.0, 1.0).to_hex(),
            ]
        }
        _ => {
            // Default to midnight-violet static colors
            [
                "E0B3FF".to_string(),
                "B36BFF".to_string(),
                "6A2CFF".to_string(),
                "2B0F6B".to_string(),
            ]
        }
    }
}

fn sample_two_color_wave(c1: Color, c2: Color, t: f64) -> [String; 4] {
    let f0 = (t.sin() + 1.0) / 2.0;
    let f1 = ((t - 0.8).sin() + 1.0) / 2.0;
    let f2 = ((t - 1.6).sin() + 1.0) / 2.0;
    let f3 = ((t - 2.4).sin() + 1.0) / 2.0;
    [
        Color::lerp(c2, c1, f0).to_hex(),
        Color::lerp(c2, c1, f1).to_hex(),
        Color::lerp(c2, c1, f2).to_hex(),
        Color::lerp(c2, c1, f3).to_hex(),
    ]
}

fn sample_palette_wave(palette: &[Color], t: f64) -> [String; 4] {
    let n = palette.len() as f64;
    let mut out = [String::new(), String::new(), String::new(), String::new()];
    for z in 0..4 {
        let pos = (t + z as f64).rem_euclid(n);
        let i0 = pos.floor() as usize % palette.len();
        let i1 = (i0 + 1) % palette.len();
        let frac = pos - pos.floor();
        let c = Color::lerp(palette[i0], palette[i1], frac);
        out[z] = c.to_hex();
    }
    out
}
