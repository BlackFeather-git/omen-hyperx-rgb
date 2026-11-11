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

    // CAVA Fast Bass Equaliser for HP OMEN / HyperX 4-Zone RGB
    // Concentrates 100% of FFT spectrum on pure sub-bass & bass frequencies (20 Hz - 200 Hz)
    // with 60 FPS polling and minimal noise-reduction latency for zero-lag beat response.
    let config_content = r#"# CAVA Fast Bass Pulse for HP OMEN / HyperX 4-Zone RGB
[general]
framerate = 60
bars = 4
lower_cutoff_freq = 20
higher_cutoff_freq = 200

[input]
method = pulse
source = auto

[output]
method = raw
raw_target = /dev/stdout
data_format = binary
bit_format = 8bit
channels = mono

[smoothing]
noise_reduction = 0.10
monstercat = 0
gravity = 250

[eq]
1 = 1.0
2 = 1.2
3 = 1.4
4 = 1.6
"#;
    fs::write(&path, config_content)?;
    Ok(path)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CavaFrame {
    Fresh([f64; 4]),
    Stale([f64; 4]),
    Ended,
}

#[derive(Debug, Clone)]
pub struct BassWave {
    buffer: [f64; 4],
}

impl BassWave {
    pub fn new() -> Self {
        Self { buffer: [0.0; 4] }
    }

    /// Advances the bass ripple wave by one frame.
    /// `raw_amplitudes`: 4-byte frame from CAVA (pure bass frequencies 20 Hz - 200 Hz).
    /// Returns 4 zone multipliers [WASD, Left, Center, Right] in range [0.0, 1.0].
    pub fn step(&mut self, raw_amplitudes: [u8; 4]) -> [f64; 4] {
        let lut = get_amp_lut();

        // Detect peak bass punch across the 20 - 200 Hz spectrum
        let peak_raw = raw_amplitudes[0]
            .max(raw_amplitudes[1])
            .max(raw_amplitudes[2])
            .max(raw_amplitudes[3]);

        let instant_bass = lut[peak_raw as usize];

        // Propagate wave from WASD -> Left -> Center -> Right with decay
        let w3 = (self.buffer[3] * 0.40).max(self.buffer[2] * 0.82);
        let w2 = (self.buffer[2] * 0.40).max(self.buffer[1] * 0.88);
        let w1 = (self.buffer[1] * 0.40).max(self.buffer[0] * 0.94);
        let w0 = instant_bass;

        self.buffer = [w0, w1, w2, w3];
        self.buffer
    }

    #[allow(dead_code)]
    pub fn current(&self) -> [f64; 4] {
        self.buffer
    }
}

pub struct CavaStream {
    child: Child,
    stdout: std::process::ChildStdout,
    carry: [u8; 3],
    carry_len: usize,
    last_frame: [u8; 4],
    bass_wave: BassWave,
    is_dead: bool,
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
            bass_wave: BassWave::new(),
            is_dead: false,
        })
    }

    /// Drains OS pipe non-blockingly with permanent 4-byte frame alignment via a carry buffer.
    /// Panic-safe boundary reconstitution across fragmented reads.
    pub fn read_latest_frame(&mut self) -> CavaFrame {
        if self.is_dead {
            return CavaFrame::Ended;
        }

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
                    // Combine carry bytes with newly read bytes (1027 bytes on stack)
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
                Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    stream_ended = true;
                    break;
                }
            }
        }

        if stream_ended {
            self.is_dead = true;
            let _ = self.child.wait(); // Reap zombie child process
            if latest_chunk.is_none() {
                return CavaFrame::Ended;
            }
        }

        if let Some(f) = latest_chunk {
            self.last_frame = f;
            let wave = self.bass_wave.step(f);
            CavaFrame::Fresh(wave)
        } else {
            let wave = self.bass_wave.step([0, 0, 0, 0]);
            CavaFrame::Stale(wave)
        }
    }
}

impl Drop for CavaStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Precomputed 256-entry power curve LUT: (i / 255.0).powf(1.7)
static AMP_LUT: std::sync::OnceLock<[f64; 256]> = std::sync::OnceLock::new();
fn get_amp_lut() -> &'static [f64; 256] {
    AMP_LUT.get_or_init(|| {
        let mut lut = [0.0; 256];
        for i in 0..256 {
            let norm = i as f64 / 255.0;
            // High-contrast gamma curve: suppresses low idle hum & delivers punchy kick contrast
            lut[i] = norm.powf(1.7);
        }
        lut
    })
}

/// Modulate base colors with Bass-Only Propagating Shockwave:
/// - Zone 0 (WASD):   Epicenter of the bass kick (instant 0-latency reaction)
/// - Zone 1 (Left):   First wave crest immediately following WASD
/// - Zone 2 (Center): Wave propagating outward across chassis
/// - Zone 3 (Right):  Wave dissipating at right perimeter / numpad
/// Ambient floor is reduced to 4% so keys stay dark between beats and flash with high contrast.
pub fn modulate_colors(
    base: &[Color; 4],
    wave_multipliers: [f64; 4],
) -> [Color; 4] {
    let mut out = *base;

    for i in 0..4 {
        let factor = wave_multipliers[i].clamp(0.0, 1.0);

        // 8% ambient floor ensures snappy dark-to-bright dynamic range
        let min_c = base[i].scale(0.08);
        let target_c = base[i];

        out[i] = Color::lerp(min_c, target_c, factor);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_carry_buffer_fragmented_stream() {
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
        let wave = [0.8, 0.5, 0.2, 0.1];
        let out1 = modulate_colors(&base, wave);
        let out2 = modulate_colors(&base, wave);
        assert_eq!(out1, out2);
    }

    #[test]
    fn test_bass_wave_propagation() {
        let mut wave = BassWave::new();
        // Step 0: Massive kick drum hit at t=0
        let frame0 = wave.step([255, 255, 100, 20]);
        assert_eq!(frame0[0], 1.0); // WASD lights up first!
        assert_eq!(frame0[1], 0.0);
        assert_eq!(frame0[2], 0.0);
        assert_eq!(frame0[3], 0.0);

        // Step 1: Bass sound cuts off (0, 0, 0, 0) -> wave shifts right!
        let frame1 = wave.step([0, 0, 0, 0]);
        assert_eq!(frame1[0], 0.0);
        assert!(frame1[1] > 0.90); // Left receives the wave!
        assert_eq!(frame1[2], 0.0);
        assert_eq!(frame1[3], 0.0);

        // Step 2: Wave advances to Center!
        let frame2 = wave.step([0, 0, 0, 0]);
        assert!(frame2[2] > 0.75); // Center receives the wave!

        // Step 3: Wave advances to Right!
        let frame3 = wave.step([0, 0, 0, 0]);
        assert!(frame3[3] > 0.60); // Right receives the wave!

        // Step 4: Decay
        let frame4 = wave.step([0, 0, 0, 0]);
        assert!(frame4[3] < frame3[3]);
    }
}
