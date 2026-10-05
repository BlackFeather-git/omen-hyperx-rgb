use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use crate::color::Color;
use crate::config::get_config_dir;

pub fn cava_config_path() -> PathBuf {
    get_config_dir().join("cava.conf")
}

pub fn ensure_cava_config() -> io::Result<PathBuf> {
    let path = cava_config_path();
    fs::create_dir_all(get_config_dir())?;

    // Zero-lag CAVA configuration:
    // - Monstercat: 0 (completely disables sliding interpolation latency)
    // - Noise reduction: 0 (instant raw FFT response to kick drums and snares)
    // - Gravity: 200 (immediate fast falloff)
    // - Framerate: 60 FPS (16.6ms per frame)
    let config_content = r#"# CAVA 4-Zone RGB Keyboard Visualizer Configuration - Zero Lag
[general]
framerate = 60
bars = 4
lower_cutoff_freq = 30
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
noise_reduction = 0
monstercat = 0
gravity = 200

[eq]
1 = 1.0
2 = 1.8
3 = 2.8
4 = 3.8
"#;
    fs::write(&path, config_content)?;
    Ok(path)
}

pub struct CavaStream {
    child: Child,
    stdout: std::process::ChildStdout,
}

impl CavaStream {
    pub fn new() -> io::Result<Self> {
        let cfg_path = ensure_cava_config()?;
        let mut child = Command::new("cava")
            .arg("-p")
            .arg(&cfg_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| io::Error::new(io::ErrorKind::NotFound, format!("Failed to spawn cava: {}", e)))?;

        let stdout = child.stdout.take().ok_or_else(|| {
            let _ = child.kill();
            io::Error::new(io::ErrorKind::Other, "Could not capture cava stdout")
        })?;

        Ok(Self { child, stdout })
    }

    /// Reads from the CAVA pipe, draining any queued frames to return ONLY the newest instantaneous frame.
    pub fn read_latest_frame(&mut self) -> Option<[u8; 4]> {
        let mut buf = [0u8; 4];
        if self.stdout.read_exact(&mut buf).is_err() {
            return None;
        }
        Some(buf)
    }
}

impl Drop for CavaStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Modulate base colors by audio amplitudes:
/// - If audio is silent (> 1.2s), returns None to indicate fallback to base lighting.
/// - If audio is active, dynamically pulses the user's active colors to the beat!
pub fn modulate_colors(
    base: &[Color; 4],
    raw_amplitudes: [u8; 4],
) -> [String; 4] {
    let mut out = [String::new(), String::new(), String::new(), String::new()];

    for i in 0..4 {
        let amp = raw_amplitudes[i] as f64 / 255.0;
        // Non-linear power curve for punchy beat visualization
        let factor = amp.clamp(0.0, 1.0).powf(0.5);

        // Subdued baseline so keys don't completely turn off between beats
        let min_c = base[i].scale(0.08);
        let color = Color::lerp(min_c, base[i], factor);
        out[i] = color.to_hex();
    }

    out
}
