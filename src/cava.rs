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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CavaFrame {
    Fresh([u8; 4]),
    Stale([u8; 4]),
    Ended,
}

pub struct CavaStream {
    child: Child,
    stdout: std::process::ChildStdout,
    carry: [u8; 3],
    carry_len: usize,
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
            carry: [0; 3],
            carry_len: 0,
            last_frame: [0, 0, 0, 0],
        })
    }

    /// Drains OS pipe non-blockingly with permanent 4-byte frame alignment via a carry buffer.
    pub fn read_latest_frame(&mut self) -> CavaFrame {
        let mut temp = [0u8; 1024];
        let mut latest_chunk = None;
        let mut stream_ended = false;

        loop {
            match self.stdout.read(&mut temp) {
                Ok(0) => {
                    stream_ended = true;
                    break;
                }
                Ok(n) => {
                    // Combine carry bytes with newly read bytes
                    let mut combined = [0u8; 1024 + 3];
                    let total = self.carry_len + n;
                    combined[..self.carry_len].copy_from_slice(&self.carry[..self.carry_len]);
                    combined[self.carry_len..total].copy_from_slice(&temp[..n]);

                    let full_frames_bytes = total - (total % 4);
                    if full_frames_bytes >= 4 {
                        let last_idx = full_frames_bytes - 4;
                        latest_chunk = Some([
                            combined[last_idx],
                            combined[last_idx + 1],
                            combined[last_idx + 2],
                            combined[last_idx + 3],
                        ]);
                    }

                    // Save leftover tail (0..=3 bytes)
                    let rem = total % 4;
                    self.carry_len = rem;
                    if rem > 0 {
                        self.carry[..rem].copy_from_slice(&combined[full_frames_bytes..total]);
                    }
                }
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    stream_ended = true;
                    break;
                }
            }
        }

        if stream_ended && latest_chunk.is_none() {
            return CavaFrame::Ended;
        }

        if let Some(f) = latest_chunk {
            self.last_frame = f;
            CavaFrame::Fresh(f)
        } else {
            CavaFrame::Stale(self.last_frame)
        }
    }
}

impl Drop for CavaStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Precomputed 256-entry power curve LUT: (i / 255.0).powf(0.55)
static AMP_LUT: std::sync::OnceLock<[f64; 256]> = std::sync::OnceLock::new();
fn get_amp_lut() -> &'static [f64; 256] {
    AMP_LUT.get_or_init(|| {
        let mut lut = [0.0; 256];
        for i in 0..256 {
            lut[i] = (i as f64 / 255.0).powf(0.55);
        }
        lut
    })
}

/// Smoothstep hermite curve between edge0 and edge1
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Quantizes an 8-bit color channel to 32 discrete perceptual steps,
/// preserving 255 at the ceiling and snapping micro-fluctuations so dirty-zone suppression fires.
#[inline(always)]
fn quantize_channel(c: u8) -> u8 {
    (c & 0xF8) | (c >> 5)
}

/// Modulate base colors with 4-Band Equaliser & Harmonic Color Bloom:
/// Output is quantized into 32 discrete perceptual bins to ensure dirty-zone skip triggers during steady music.
pub fn modulate_colors(
    base: &[Color; 4],
    raw_amplitudes: [u8; 4],
) -> [Color; 4] {
    let lut = get_amp_lut();
    let mut out = *base;

    for i in 0..4 {
        let raw = raw_amplitudes[i];
        let factor = lut[raw as usize];
        let amp = raw as f64 / 255.0;

        // Subdued baseline so keys have ambient glow between beats
        let min_c = base[i].scale(0.12);
        let mut target_c = base[i];

        // Harmonic Color Bloom: Smoothly blend toward high vibrancy on intense drops (70% - 90%)
        if i == 0 || i == 1 {
            let bloom = smoothstep(0.70, 0.90, amp);
            if bloom > 0.0 {
                let vibrant = target_c.boost_vibrancy();
                target_c = Color::lerp(target_c, vibrant, bloom);
            }
        }

        let blended = Color::lerp(min_c, target_c, factor);
        out[i] = Color::new(
            quantize_channel(blended.r),
            quantize_channel(blended.g),
            quantize_channel(blended.b),
        );
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quantize_channel_limits() {
        assert_eq!(quantize_channel(0), 0);
        assert_eq!(quantize_channel(255), 255);
        // Micro-fluctuations within 8 values should produce identical results
        assert_eq!(quantize_channel(100), quantize_channel(101));
    }

    #[test]
    fn test_smoothstep() {
        assert_eq!(smoothstep(0.0, 1.0, 0.0), 0.0);
        assert_eq!(smoothstep(0.0, 1.0, 1.0), 1.0);
        assert_eq!(smoothstep(0.0, 1.0, 0.5), 0.5);
    }

    #[test]
    fn test_carry_buffer_fragmented_stream() {
        // Simulates fragmented pipe reads: [1, 2], then [3, 4, 10, 20], then [30, 40]
        let mut carry = [0u8; 3];
        let mut carry_len = 0usize;

        let process_chunk = |chunk: &[u8], carry: &mut [u8; 3], carry_len: &mut usize| -> Option<[u8; 4]> {
            let mut combined = [0u8; 16];
            let total = *carry_len + chunk.len();
            combined[..*carry_len].copy_from_slice(&carry[..*carry_len]);
            combined[*carry_len..total].copy_from_slice(chunk);

            let full_frames_bytes = total - (total % 4);
            let mut chunk_res = None;
            if full_frames_bytes >= 4 {
                let last_idx = full_frames_bytes - 4;
                chunk_res = Some([
                    combined[last_idx],
                    combined[last_idx + 1],
                    combined[last_idx + 2],
                    combined[last_idx + 3],
                ]);
            }

            let rem = total % 4;
            *carry_len = rem;
            if rem > 0 {
                carry[..rem].copy_from_slice(&combined[full_frames_bytes..total]);
            }
            chunk_res
        };

        // Chunk 1: 2 bytes (partial frame)
        assert_eq!(process_chunk(&[1, 2], &mut carry, &mut carry_len), None);
        assert_eq!(carry_len, 2);

        // Chunk 2: 4 bytes (completes frame 1: [1, 2, 3, 4], and leaves [10, 20])
        let f2 = process_chunk(&[3, 4, 10, 20], &mut carry, &mut carry_len);
        assert_eq!(f2, Some([1, 2, 3, 4]));
        assert_eq!(carry_len, 2);

        // Chunk 3: 2 bytes (completes frame 2: [10, 20, 30, 40])
        let f3 = process_chunk(&[30, 40], &mut carry, &mut carry_len);
        assert_eq!(f3, Some([10, 20, 30, 40]));
        assert_eq!(carry_len, 0);
    }

    #[test]
    fn test_modulate_colors_determinism() {
        let base = [
            Color::new(255, 0, 128),
            Color::new(0, 255, 64),
            Color::new(64, 128, 255),
            Color::new(255, 255, 255),
        ];
        let amp = [120, 200, 50, 10];
        let out1 = modulate_colors(&base, amp);
        let out2 = modulate_colors(&base, amp);
        assert_eq!(out1, out2);
    }
}
