use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::color::Color;
use crate::config::{get_config_dir, restore_last_static};
use crate::hw::set_4zones;

pub fn cava_config_path() -> PathBuf {
    get_config_dir().join("cava.conf")
}

pub fn ensure_cava_config() -> io::Result<PathBuf> {
    let path = cava_config_path();
    fs::create_dir_all(get_config_dir())?;
    
    // Balanced EQ curve to compensate for natural -6dB/octave acoustic rolloff
    // This ensures Mids and Treble light up with the same intensity as Bass
    let config_content = r#"# CAVA 4-Zone RGB Keyboard Visualizer Configuration
[general]
framerate = 35
bars = 4
lower_cutoff_freq = 35
higher_cutoff_freq = 15000

[input]
method = pulse
source = auto

[output]
method = raw
raw_target = /dev/stdout
data_format = binary
bit_format = 8bit

[smoothing]
noise_reduction = 45
monstercat = 1
gravity = 130

[eq]
1 = 0.85
2 = 1.65
3 = 2.45
4 = 3.30
"#;
    fs::write(&path, config_content)?;
    Ok(path)
}

pub fn run_cava_loop(
    colors: Option<[Color; 4]>,
    running: Arc<AtomicBool>,
) -> io::Result<()> {
    let cfg_path = ensure_cava_config()?;

    // Dynamic, punchy peak colors for the 4 zones:
    // Zone 0 (Sub-Bass): Lilac / Electric Fuchsia (#E0B3FF)
    // Zone 1 (Low-Mids): Vibrant Violet (#B36BFF)
    // Zone 2 (High-Mids): Bright Royal Indigo (#7B42FF)
    // Zone 3 (Treble): Crisp Cyber Cyan / White (#80E5FF)
    let peak_colors = colors.unwrap_or([
        Color::from_hex("E0B3FF").unwrap(), // Zone 0: Bass
        Color::from_hex("B36BFF").unwrap(), // Zone 1: Low-Mid
        Color::from_hex("7B42FF").unwrap(), // Zone 2: High-Mid
        Color::from_hex("80E5FF").unwrap(), // Zone 3: Treble
    ]);

    // Baseline dark glow when quiet
    let min_colors = [
        Color::from_hex("10081C").unwrap(),
        Color::from_hex("0D0618").unwrap(),
        Color::from_hex("0A0414").unwrap(),
        Color::from_hex("080512").unwrap(),
    ];

    let mut child: Child = Command::new("cava")
        .arg("-p")
        .arg(&cfg_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| io::Error::new(io::ErrorKind::NotFound, format!("Failed to spawn cava: {}. Is cava installed?", e)))?;

    let mut stdout = match child.stdout.take() {
        Some(s) => s,
        None => {
            let _ = child.kill();
            return Err(io::Error::new(io::ErrorKind::Other, "Could not capture cava stdout"));
        }
    };

    let mut buf = [0u8; 4];
    let mut silent_frames = 0usize;
    let mut is_in_fallback = false;

    while running.load(Ordering::SeqCst) {
        match stdout.read_exact(&mut buf) {
            Ok(_) => {
                let (b0, b1, b2, b3) = (buf[0], buf[1], buf[2], buf[3]);

                if b0 == 0 && b1 == 0 && b2 == 0 && b3 == 0 {
                    silent_frames += 1;
                    if silent_frames > 45 {
                        // After ~1.3s of silence: restore original static colors
                        if !is_in_fallback {
                            restore_last_static();
                            is_in_fallback = true;
                        }
                        thread::sleep(Duration::from_millis(25));
                        continue;
                    }
                } else {
                    silent_frames = 0;
                    is_in_fallback = false;
                }

                // Non-linear perceptual scaling: powf(0.55) lifts mids and highs out of darkness
                let factor0 = (b0 as f64 / 255.0).clamp(0.0, 1.0).powf(0.55);
                let factor1 = (b1 as f64 / 255.0).clamp(0.0, 1.0).powf(0.55);
                let factor2 = (b2 as f64 / 255.0).clamp(0.0, 1.0).powf(0.55);
                let factor3 = (b3 as f64 / 255.0).clamp(0.0, 1.0).powf(0.55);

                let z0 = Color::lerp(min_colors[0], peak_colors[0], factor0).to_hex();
                let z1 = Color::lerp(min_colors[1], peak_colors[1], factor1).to_hex();
                let z2 = Color::lerp(min_colors[2], peak_colors[2], factor2).to_hex();
                let z3 = Color::lerp(min_colors[3], peak_colors[3], factor3).to_hex();

                let _ = set_4zones(&z0, &z1, &z2, &z3);
            }
            Err(_) => break,
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}
