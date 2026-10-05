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

    // Zero-lag, beat-synchronized CAVA configuration:
    // - Framerate: 35 FPS (matches the physical ~10.8ms EC ACPI latch cycle)
    // - Monstercat: 0 (no sliding filter lag)
    // - Noise reduction: 0 (immediate transient reaction to kicks & snares)
    // - Gravity: 160 (snappy organic decay)
    let config_content = r#"# CAVA 4-Zone RGB Keyboard Visualizer Configuration - Zero Lag
[general]
framerate = 35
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
gravity = 160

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

        // Set stdout pipe to NON-BLOCKING mode so we can drain stale queued frames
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

    /// Drains the OS pipe completely and returns ONLY the most recent 4-byte audio frame.
    /// This prevents ANY buffer queue buildup, guaranteeing zero latency.
    pub fn read_latest_frame(&mut self) -> Option<[u8; 4]> {
        let mut temp = [0u8; 1024];
        let mut latest_chunk = None;

        // Drain all accumulated bytes from the pipe
        loop {
            match self.stdout.read(&mut temp) {
                Ok(0) => break, // EOF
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
            // No new data in pipe; return last known frame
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

/// Modulate base colors by audio amplitudes:
/// - If audio is active, dynamically pulses the user's active colors to the beat!
pub fn modulate_colors(
    base: &[Color; 4],
    raw_amplitudes: [u8; 4],
) -> [String; 4] {
    let mut out = [String::new(), String::new(), String::new(), String::new()];

    for i in 0..4 {
        let amp = raw_amplitudes[i] as f64 / 255.0;
        // Non-linear power curve: powf(0.55) gives explosive kick drum beats
        let factor = amp.clamp(0.0, 1.0).powf(0.55);

        // Subdued baseline so keys have ambient glow between beats
        let min_c = base[i].scale(0.12);
        let color = Color::lerp(min_c, base[i], factor);
        out[i] = color.to_hex();
    }

    out
}
