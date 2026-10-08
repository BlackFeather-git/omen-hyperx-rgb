use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use std::io::Write;
use crate::color::Color;

pub const SYSFS_BASE: &str = "/sys/devices/platform/omen-hyperx-rgb";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hex6(pub [u8; 6]);

impl Hex6 {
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

    pub fn parse(s: &str) -> Result<Self, io::Error> {
        let clean = s.trim().trim_start_matches('#');
        if clean.len() != 6 || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid 6-character hex color"));
        }
        let bytes = clean.as_bytes();
        let mut out = [0u8; 6];
        for i in 0..6 {
            out[i] = bytes[i].to_ascii_uppercase();
        }
        Ok(Hex6(out))
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("000000")
    }
}

pub fn is_driver_loaded() -> bool {
    Path::new(SYSFS_BASE).exists()
}

pub fn sysfs_path(node: &str) -> PathBuf {
    PathBuf::from(SYSFS_BASE).join(node)
}

pub fn write_node(node: &str, val: &str) -> io::Result<()> {
    let path = sysfs_path(node);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("Failed to open node {}: {}", path.display(), e)))?;
    let mut data = val.trim().to_string();
    data.push('\n');
    file.write_all(data.as_bytes())
}

pub fn read_node(node: &str) -> io::Result<String> {
    let path = sysfs_path(node);
    let content = fs::read_to_string(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("Failed to read node {}: {}", path.display(), e)))?;
    Ok(content.trim().to_string())
}

/// Zero-allocation, stack-buffered atomic commit to the /zones sysfs node.
/// Formats "RRGGBB RRGGBB RRGGBB RRGGBB\n" directly into a 28-byte array.
pub fn write_zones_atomic(colors: &[Color; 4]) -> io::Result<()> {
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

    let path = sysfs_path("zones");
    if let Ok(mut file) = fs::OpenOptions::new().write(true).open(&path) {
        if file.write_all(&buf).is_ok() {
            return Ok(());
        }
    }

    // Fallback if running on older driver: individual nodes
    let _ = write_node("wasd", h0.as_str());
    let _ = write_node("left", h1.as_str());
    let _ = write_node("center", h2.as_str());
    let _ = write_node("right", h3.as_str());
    Ok(())
}

pub fn set_4zones(wasd: &str, left: &str, center: &str, right: &str) -> io::Result<()> {
    let h0 = Hex6::parse(wasd)?;
    let h1 = Hex6::parse(left)?;
    let h2 = Hex6::parse(center)?;
    let h3 = Hex6::parse(right)?;
    let c0 = Color::from_hex(h0.as_str()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let c1 = Color::from_hex(h1.as_str()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let c2 = Color::from_hex(h2.as_str()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let c3 = Color::from_hex(h3.as_str()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    write_zones_atomic(&[c0, c1, c2, c3])
}

pub fn read_all_zones() -> io::Result<[String; 4]> {
    if let Ok(content) = read_node("zones") {
        let parts: Vec<&str> = content.split_whitespace().collect();
        if parts.len() == 4 {
            return Ok([
                parts[0].to_string(),
                parts[1].to_string(),
                parts[2].to_string(),
                parts[3].to_string(),
            ]);
        }
    }

    let wasd = read_node("wasd")?;
    let left = read_node("left")?;
    let center = read_node("center")?;
    let right = read_node("right")?;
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
