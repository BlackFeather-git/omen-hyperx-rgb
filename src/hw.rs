use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SYSFS_BASE: &str = "/sys/devices/platform/omen-hyperx-rgb";

pub fn is_driver_loaded() -> bool {
    Path::new(SYSFS_BASE).exists()
}

pub fn sysfs_path(node: &str) -> PathBuf {
    PathBuf::from(SYSFS_BASE).join(node)
}

pub fn write_node(node: &str, val: &str) -> io::Result<()> {
    let path = sysfs_path(node);
    if !path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Driver node {} does not exist. Is omen_hyperx_rgb loaded?", path.display()),
        ));
    }
    fs::write(&path, format!("{}\n", val.trim()))
}

pub fn read_node(node: &str) -> io::Result<String> {
    let path = sysfs_path(node);
    if !path.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Driver node {} does not exist", path.display()),
        ));
    }
    let content = fs::read_to_string(&path)?;
    Ok(content.trim().to_string())
}

pub fn set_all(hex: &str) -> io::Result<()> {
    write_node("all", hex)
}

pub fn set_4zones(wasd: &str, left: &str, center: &str, right: &str) -> io::Result<()> {
    // Fast path: Atomic 4-zone single WMI commit (10.8ms total instead of 43.2ms)
    let payload = format!("{} {} {} {}", wasd, left, center, right);
    if write_node("zones", &payload).is_ok() {
        return Ok(());
    }

    // Fallback if running on older kernel module without /zones
    write_node("wasd", wasd)?;
    write_node("left", left)?;
    write_node("center", center)?;
    write_node("right", right)?;
    Ok(())
}

pub fn read_all_zones() -> io::Result<[String; 4]> {
    let wasd = read_node("wasd")?;
    let left = read_node("left")?;
    let center = read_node("center")?;
    let right = read_node("right")?;
    Ok([wasd, left, center, right])
}
