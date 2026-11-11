use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::color::Color;

pub const SYSFS_BASE: &str = "/sys/devices/platform/omen-hyperx-rgb";
const ZONES_NODE_PATH: &str = "/sys/devices/platform/omen-hyperx-rgb/zones";
const DEDUP_TTL: Duration = Duration::from_millis(1800);

struct PersistentZonesHandle {
    file: Option<File>,
    last_frame: Option<[Color; 4]>,
    last_write: Instant,
}

static ZONES_HANDLE: Mutex< Option<PersistentZonesHandle> > = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hex6(pub [u8; 6]);

impl Hex6 {
    #[inline]
    pub const fn from_color(c: &Color) -> Self {
        const HEX_CHARS: &[u8; 16] = b"0123456789ABCDEF";
        let r_hi = HEX_CHARS[(c.r >> 4) as usize];
        let r_lo = HEX_CHARS[(c.r & 0x0F) as usize];
        let g_hi = HEX_CHARS[(c.g >> 4) as usize];
        let g_lo = HEX_CHARS[(c.g & 0x0F) as usize];
        let b_hi = HEX_CHARS[(c.b >> 4) as usize];
        let b_lo = HEX_CHARS[(c.b & 0x0F) as usize];
        Hex6([r_hi, r_lo, g_hi, g_lo, b_hi, b_lo])
    }

    #[allow(dead_code)]
    pub fn parse(s: &str) -> Result<Self, io::Error> {
        let col = Color::from_hex(s)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        Ok(Self::from_color(&col))
    }

    #[inline]
    #[allow(dead_code)]
    pub fn to_color(&self) -> Color {
        Color::from_hex(self.as_str()).unwrap_or(Color::BLACK)
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        // Guaranteed valid ASCII hex digits by construction
        std::str::from_utf8(&self.0).unwrap_or("000000")
    }
}

#[inline]
pub fn is_driver_loaded() -> bool {
    Path::new(SYSFS_BASE).exists()
}

#[inline]
pub fn sysfs_path(node: &str) -> PathBuf {
    Path::new(SYSFS_BASE).join(node)
}

pub fn write_node(node: &str, val: &str) -> io::Result<()> {
    let path = sysfs_path(node);
    let mut file = OpenOptions::new()
        .write(true)
        .open(&path)
        .map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("Failed to open sysfs node {}: {}", path.display(), e),
            )
        })?;

    let trimmed = val.trim();
    let mut stack_buf = [0u8; 64];
    if trimmed.len() < stack_buf.len() {
        stack_buf[..trimmed.len()].copy_from_slice(trimmed.as_bytes());
        stack_buf[trimmed.len()] = b'\n';
        file.write_all(&stack_buf[..=trimmed.len()])
    } else {
        let mut data = String::with_capacity(trimmed.len() + 1);
        data.push_str(trimmed);
        data.push('\n');
        file.write_all(data.as_bytes())
    }
}

pub fn read_node(node: &str) -> io::Result<String> {
    let path = sysfs_path(node);
    let content = fs::read_to_string(&path).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!("Failed to read sysfs node {}: {}", path.display(), e),
        )
    })?;
    Ok(content.trim().to_string())
}

#[inline]
fn format_zones_buf(colors: &[Color; 4]) -> ([u8; 28], [Hex6; 4]) {
    let mut buf = [b' '; 28];
    let h0 = Hex6::from_color(&colors[0]);
    let h1 = Hex6::from_color(&colors[1]);
    let h2 = Hex6::from_color(&colors[2]);
    let h3 = Hex6::from_color(&colors[3]);

    buf[0..6].copy_from_slice(&h0.0);
    buf[6] = b' ';
    buf[7..13].copy_from_slice(&h1.0);
    buf[13] = b' ';
    buf[14..20].copy_from_slice(&h2.0);
    buf[20] = b' ';
    buf[21..27].copy_from_slice(&h3.0);
    buf[27] = b'\n';

    (buf, [h0, h1, h2, h3])
}

/// Zero-allocation, stack-buffered atomic commit to the `/zones` sysfs node.
/// Keeps a persistent file descriptor open across 30 FPS frames and deduplicates
/// consecutive identical frames in userspace before making a syscall.
pub fn write_zones_atomic(colors: &[Color; 4]) -> io::Result<()> {
    let (buf, hexes) = format_zones_buf(colors);
    let now = Instant::now();

    if let Ok(mut guard) = ZONES_HANDLE.lock() {
        let state = guard.get_or_insert_with(|| PersistentZonesHandle {
            file: None,
            last_frame: None,
            last_write: now.checked_sub(Duration::from_secs(10)).unwrap_or(now),
        });

        // Userspace frame deduplication within TTL window
        if let Some(prev) = &state.last_frame {
            if prev == colors && now.duration_since(state.last_write) < DEDUP_TTL {
                return Ok(());
            }
        }

        // Attempt write via cached file descriptor first
        if let Some(file) = state.file.as_mut() {
            let _ = file.seek(SeekFrom::Start(0));
            if file.write_all(&buf).is_ok() {
                state.last_frame = Some(*colors);
                state.last_write = now;
                return Ok(());
            }
            // Descriptor went stale (e.g. kernel module reloaded); drop and reopen
            state.file = None;
        }

        // Open fresh handle to /sys/devices/platform/omen-hyperx-rgb/zones
        if let Ok(mut file) = OpenOptions::new().write(true).open(ZONES_NODE_PATH) {
            if file.write_all(&buf).is_ok() {
                state.file = Some(file);
                state.last_frame = Some(*colors);
                state.last_write = now;
                return Ok(());
            }
        }
    } else if let Ok(mut file) = OpenOptions::new().write(true).open(ZONES_NODE_PATH) {
        if file.write_all(&buf).is_ok() {
            return Ok(());
        }
    }

    // Fallback if running on older driver without atomic `zones` attribute:
    // Properly propagate errors instead of silently succeeding when driver is absent!
    write_node("wasd", hexes[0].as_str())?;
    write_node("left", hexes[1].as_str())?;
    write_node("center", hexes[2].as_str())?;
    write_node("right", hexes[3].as_str())?;
    Ok(())
}

pub fn set_4zones(wasd: &str, left: &str, center: &str, right: &str) -> io::Result<()> {
    let c0 = Color::from_hex(wasd).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let c1 = Color::from_hex(left).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let c2 = Color::from_hex(center).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let c3 = Color::from_hex(right).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    write_zones_atomic(&[c0, c1, c2, c3])
}

pub fn read_all_zones() -> io::Result<[String; 4]> {
    if let Ok(content) = read_node("zones") {
        let mut iter = content.split_whitespace();
        if let (Some(z0), Some(z1), Some(z2), Some(z3)) =
            (iter.next(), iter.next(), iter.next(), iter.next())
        {
            return Ok([
                z0.trim_start_matches('#').to_string(),
                z1.trim_start_matches('#').to_string(),
                z2.trim_start_matches('#').to_string(),
                z3.trim_start_matches('#').to_string(),
            ]);
        }
    }

    let wasd = read_node("wasd")?.trim_start_matches('#').to_string();
    let left = read_node("left")?.trim_start_matches('#').to_string();
    let center = read_node("center")?.trim_start_matches('#').to_string();
    let right = read_node("right")?.trim_start_matches('#').to_string();
    Ok([wasd, left, center, right])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex6_from_color() {
        let c = Color::new(0xFF, 0x00, 0xAA);
        let h = Hex6::from_color(&c);
        assert_eq!(h.as_str(), "FF00AA");
        assert_eq!(h.to_color(), c);
    }

    #[test]
    fn test_hex6_parse_valid() {
        assert!(Hex6::parse("#FF1122").is_ok());
        assert!(Hex6::parse("aabbcc").is_ok());
        assert_eq!(Hex6::parse("aabbcc").unwrap().as_str(), "AABBCC");
    }

    #[test]
    fn test_hex6_parse_invalid() {
        assert!(Hex6::parse("xyz").is_err());
        assert!(Hex6::parse("#12345").is_err());
        assert!(Hex6::parse("").is_err());
    }
}