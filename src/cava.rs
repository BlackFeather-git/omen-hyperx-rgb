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
    if !path.exists() {
        fs::create_dir_all(get_config_dir())?;
        let default_cfg = r#"# CAVA 4-Zone RGB Keyboard Visualizer Configuration
[general]
framerate = 30
bars = 4

[input]
method = pulse
source = auto

[output]
method = raw
raw_target = /dev/stdout
data_format = binary
bit_format = 8bit

[smoothing]
noise_reduction = 55
monstercat = 1
gravity = 110

[eq]
1 = 0.8
2 = 0.9
3 = 1.0
4 = 1.2
"#;
        fs::write(&path, default_cfg)?;
    }
    Ok(path)
}

pub fn run_cava_loop(
    colors: Option<[Color; 4]>,
    running: Arc<AtomicBool>,
) -> io::Result<()> {
    let cfg_path = ensure_cava_config()?;

    // Base colors for the 4 zones: default to Midnight Violet palette if not specified
    let base_colors = colors.unwrap_or([
        Color::from_hex("E0B3FF").unwrap(), // WASD: Lilac
        Color::from_hex("B36BFF").unwrap(), // Left: Medium Violet
        Color::from_hex("6A2CFF").unwrap(), // Center: Deep Violet
        Color::from_hex("2B0F6B").unwrap(), // Right: Midnight Navy
    ]);

    // Off/minimum baseline colors (subtle dark tint when silent)
    let min_colors = [
        Color::from_hex("150820").unwrap(),
        Color::from_hex("10061A").unwrap(),
        Color::from_hex("0D0517").unwrap(),
        Color::from_hex("080310").unwrap(),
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
                        // After ~1.5s of silence: restore original static color
                        if !is_in_fallback {
                            restore_last_static();
                            is_in_fallback = true;
                        }
                        thread::sleep(Duration::from_millis(30));
                        continue;
                    }
                } else {
                    silent_frames = 0;
                    is_in_fallback = false;
                }

                // Map 0..255 amplitude to zone colors
                let factor0 = (b0 as f64 / 255.0).clamp(0.0, 1.0);
                let factor1 = (b1 as f64 / 255.0).clamp(0.0, 1.0);
                let factor2 = (b2 as f64 / 255.0).clamp(0.0, 1.0);
                let factor3 = (b3 as f64 / 255.0).clamp(0.0, 1.0);

                // Dynamically interpolate between min_colors and peak base_colors
                let z0 = Color::lerp(min_colors[0], base_colors[0], factor0).to_hex();
                let z1 = Color::lerp(min_colors[1], base_colors[1], factor1).to_hex();
                let z2 = Color::lerp(min_colors[2], base_colors[2], factor2).to_hex();
                let z3 = Color::lerp(min_colors[3], base_colors[3], factor3).to_hex();

                let _ = set_4zones(&z0, &z1, &z2, &z3);
            }
            Err(_) => break,
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}
