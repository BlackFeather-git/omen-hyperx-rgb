use std::fs;
use std::io::{self, Read};
use std::os::unix::io::AsRawFd;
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

    // CAVA 2.0 4-Band Graphic Equaliser:
    // Zone 0 (WASD):   Sub-bass rumble (kick drums, 808s, low sweeps: 20 Hz – 120 Hz)
    // Zone 1 (Left):   Mid-bass & Snare punch (120 Hz – 500 Hz)
    // Zone 2 (Center): Midrange vocals & lead synths (500 Hz – 3000 Hz)
    // Zone 3 (Right):  Treble & High sparkle (3000 Hz – 16000 Hz)
    let config_content = r#"# CAVA 2.0 4-Band Graphic Equaliser for HP OMEN / HyperX 4-Zone RGB
[general]
framerate = 30
bars = 4
lower_cutoff_freq = 20
higher_cutoff_freq = 16000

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
gravity = 140

[eq]
1 = 1.0
2 = 1.6
3 = 2.4
4 = 3.2
"#;
    fs::write(&path, config_content)?;
    Ok(path)
}

pub struct CavaStream {
    child: Child,
    stdout: std::process::ChildStdout,
    last_frame: [u8; 4],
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

        unsafe {
            let fd = stdout.as_raw_fd();
            let flags = libc::fcntl(fd, libc::F_GETFL, 0);
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }

        Ok(Self {
            child,
            stdout,
            last_frame: [0, 0, 0, 0],
        })
    }

    /// Drains the OS pipe non-blockingly and returns the latest unbuffered 4-band audio frame.
    pub fn read_latest_frame(&mut self) -> Option<[u8; 4]> {
        let mut temp = [0u8; 1024];
        let mut latest_chunk = None;

        loop {
            match self.stdout.read(&mut temp) {
                Ok(0) => break,
                Ok(n) => {
                    if n >= 4 {
                        let rem = n % 4;
                        let start = if rem == 0 { n - 4 } else { n - rem - 4 };
                        latest_chunk = Some([
                            temp[start],
                            temp[start + 1],
                            temp[start + 2],
                            temp[start + 3],
                        ]);
                    }
                }
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => return None,
            }
        }

        if let Some(f) = latest_chunk {
            self.last_frame = f;
            Some(f)
        } else {
            Some(self.last_frame)
        }
    }
}

impl Drop for CavaStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Modulate base colors with 4-Band Equaliser & Harmonic Color Bloom:
/// - Zone 0 (WASD): Sub-bass rumble (20 Hz – 120 Hz) with Harmonic Bloom on heavy drops
/// - Zone 1 (Left): Mid-bass & Snare punch (120 Hz – 500 Hz)
/// - Zone 2 (Center): Midrange vocals & lead synths (500 Hz – 3000 Hz)
/// - Zone 3 (Right): Treble & High sparkle (3000 Hz – 16000 Hz)
pub fn modulate_colors(
    base: &[Color; 4],
    raw_amplitudes: [u8; 4],
) -> [String; 4] {
    let mut out = [String::new(), String::new(), String::new(), String::new()];

    for i in 0..4 {
        let amp = raw_amplitudes[i] as f64 / 255.0;
        let factor = amp.clamp(0.0, 1.0).powf(0.55);

        // Subdued baseline so keys have ambient glow between beats
        let min_c = base[i].scale(0.12);
        let mut target_c = base[i];

        // Harmonic Color Bloom: When sub-bass (Zone 0) or punch (Zone 1) peaks above 80%,
        // bloom toward high-energy saturation before settling back to base tone
        if (i == 0 || i == 1) && amp > 0.80 {
            target_c = target_c.boost_vibrancy();
        }

        let color = Color::lerp(min_c, target_c, factor);
        out[i] = color.to_hex();
    }

    out
}
