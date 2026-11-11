use std::fs;
use std::thread;
use std::time::Duration;

use crate::color::Color;
use crate::hw::{set_4zones, write_zones_atomic};

pub fn is_ac_online() -> bool {
    // 1. Fast path: common HP OMEN AC & USB-C PD sysfs paths
    const FAST_AC_PATHS: &[&str] = &[
        "/sys/class/power_supply/AC/online",
        "/sys/class/power_supply/ADP0/online",
        "/sys/class/power_supply/ADP1/online",
        "/sys/class/power_supply/ACAD/online",
        "/sys/class/power_supply/ucsi-source-psy-USBC000:001/online",
        "/sys/class/power_supply/ucsi-source-psy-USBC000:002/online",
    ];

    for &path in FAST_AC_PATHS {
        if let Ok(s) = fs::read_to_string(path) {
            if s.trim() == "1" {
                return true;
            }
        }
    }

    // 2. Fast path: Battery charging/full status
    for &bat_status in &[
        "/sys/class/power_supply/BAT0/status",
        "/sys/class/power_supply/BAT1/status",
    ] {
        if let Ok(s) = fs::read_to_string(bat_status) {
            let st = s.trim();
            if st == "Charging" || st == "Full" || st == "Not charging" {
                return true;
            }
        }
    }

    // 3. Fallback: scan /sys/class/power_supply for any online Mains/USB source
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(kind) = fs::read_to_string(p.join("type")) {
                let k = kind.trim();
                if k == "Mains" || k == "USB" {
                    if let Ok(online) = fs::read_to_string(p.join("online")) {
                        if online.trim() == "1" {
                            return true;
                        }
                    }
                }
            }
        }
    }

    false
}

pub fn get_battery_capacity() -> u8 {
    for &path in &[
        "/sys/class/power_supply/BAT0/capacity",
        "/sys/class/power_supply/BAT1/capacity",
    ] {
        if let Ok(s) = fs::read_to_string(path) {
            if let Ok(cap) = s.trim().parse::<u8>() {
                return cap.min(100);
            }
        }
    }

    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(kind) = fs::read_to_string(p.join("type")) {
                if kind.trim() == "Battery" {
                    if let Ok(s) = fs::read_to_string(p.join("capacity")) {
                        if let Ok(cap) = s.trim().parse::<u8>() {
                            return cap.min(100);
                        }
                    }
                }
            }
        }
    }

    100
}

#[inline]
fn commit_4(wasd: Color, left: Color, center: Color, right: Color, ms: u64) {
    let _ = write_zones_atomic(&[wasd, left, center, right]);
    thread::sleep(Duration::from_millis(ms));
}

/// Geometrically accurate electric arc animation when charger connects.
/// Physical sweep: Left (Zone 1, X=0.10) -> WASD (Zone 0, X=0.18) -> Center (Zone 2, X=0.52) -> Right (Zone 3, X=0.85)
pub fn anim_lightning_connect(restore_colors: &[String; 4]) {
    // Stage 1: Initial arc contact at Far-Left power jack flank (Zone 1)
    commit_4(
        Color::new(0x10, 0x30, 0x60), // WASD
        Color::new(0x80, 0xFF, 0xFF), // Left (X=0.10) ignites first
        Color::new(0x08, 0x10, 0x20), // Center
        Color::new(0x05, 0x08, 0x10), // Right
        85,
    );

    // Stage 2: Left flashes white, surge enters nested WASD cluster (Zone 0)
    commit_4(
        Color::new(0x80, 0xE5, 0xFF), // WASD
        Color::new(0xFF, 0xFF, 0xFF), // Left peak
        Color::new(0x10, 0x20, 0x40), // Center
        Color::new(0x08, 0x10, 0x20), // Right
        95,
    );

    // Stage 3: WASD hits blinding white-cyan, wave expands into Center
    commit_4(
        Color::new(0xFF, 0xFF, 0xFF), // WASD (X=0.18) peak
        Color::new(0x40, 0xA0, 0xFF), // Left tail
        Color::new(0x80, 0xE5, 0xFF), // Center leading edge
        Color::new(0x10, 0x20, 0x40), // Right
        105,
    );

    // Stage 4: Wave crests through Center cluster (Zone 2)
    commit_4(
        Color::new(0x40, 0x90, 0xFF), // WASD
        Color::new(0x00, 0x66, 0xCC), // Left
        Color::new(0xFF, 0xFF, 0xFF), // Center (X=0.52) peak
        Color::new(0x80, 0xE5, 0xFF), // Right leading edge
        105,
    );

    // Stage 5: Wave terminates on Right / Numpad (Zone 3) with high-voltage burst
    commit_4(
        Color::new(0x00, 0x66, 0xCC), // WASD
        Color::new(0x00, 0x33, 0x66), // Left
        Color::new(0x40, 0x90, 0xFF), // Center
        Color::new(0xFF, 0xFF, 0xFF), // Right (X=0.85) peak
        115,
    );

    // Stage 6: Full-chassis plasma reverberation
    let cyan = Color::new(0x00, 0xFF, 0xFF);
    let deep = Color::new(0x00, 0x22, 0x44);
    let glow = Color::new(0x80, 0xE5, 0xFF);
    commit_4(cyan, cyan, cyan, cyan, 80);
    commit_4(deep, deep, deep, deep, 65);
    commit_4(glow, glow, glow, glow, 85);

    let _ = set_4zones(
        &restore_colors[0],
        &restore_colors[1],
        &restore_colors[2],
        &restore_colors[3],
    );
}

/// Geometrically accurate amber/gold discharge sweep when charger disconnects.
/// Physical sweep: Right (Zone 3, X=0.85) -> Center (Zone 2, X=0.52) -> WASD (Zone 0, X=0.18) -> Left (Zone 1, X=0.10)
pub fn anim_disconnect_discharge(restore_colors: &[String; 4]) {
    // Stage 1: Power drop begins at Far-Right Numpad (Zone 3)
    commit_4(
        Color::new(0x18, 0x08, 0x00), // WASD
        Color::new(0x10, 0x05, 0x00), // Left
        Color::new(0xFF, 0x77, 0x00), // Center
        Color::new(0xFF, 0xBB, 0x00), // Right (X=0.85) peak
        85,
    );

    // Stage 2: Reverse wave sweeps across Center (Zone 2)
    commit_4(
        Color::new(0xFF, 0x66, 0x00), // WASD warming
        Color::new(0x22, 0x0A, 0x00), // Left
        Color::new(0xFF, 0xAA, 0x00), // Center (X=0.52) peak
        Color::new(0x66, 0x1A, 0x00), // Right cooling
        90,
    );

    // Stage 3: Wave drains through nested WASD cluster (Zone 0)
    commit_4(
        Color::new(0xFF, 0xAA, 0x00), // WASD (X=0.18) peak
        Color::new(0xFF, 0x66, 0x00), // Left warming
        Color::new(0x66, 0x1A, 0x00), // Center cooling
        Color::new(0x22, 0x05, 0x00), // Right ember
        90,
    );

    // Stage 4: Final ember reaches Far-Left edge (Zone 1) and fades out
    commit_4(
        Color::new(0x66, 0x1A, 0x00), // WASD cooling
        Color::new(0xFF, 0x99, 0x00), // Left (X=0.10) peak
        Color::new(0x22, 0x05, 0x00), // Center ember
        Color::new(0x10, 0x02, 0x00), // Right dark
        95,
    );

    let ember = Color::new(0x22, 0x05, 0x00);
    commit_4(ember, ember, ember, ember, 70);

    let _ = set_4zones(
        &restore_colors[0],
        &restore_colors[1],
        &restore_colors[2],
        &restore_colors[3],
    );
}