use std::fs;
use std::thread;
use std::time::Duration;

use crate::hw::{set_4zones, write_node};

pub fn is_ac_online() -> bool {
    // 1. Check Mains AC online flag
    if let Ok(s) = fs::read_to_string("/sys/class/power_supply/AC/online") {
        if s.trim() == "1" {
            return true;
        }
    }

    // 2. Check USB-C PD power sources
    for i in 1..=2 {
        let path = format!("/sys/class/power_supply/ucsi-source-psy-USBC000:00{}/online", i);
        if let Ok(s) = fs::read_to_string(&path) {
            if s.trim() == "1" {
                return true;
            }
        }
    }

    // 3. Ground truth: Battery state
    if let Ok(s) = fs::read_to_string("/sys/class/power_supply/BAT0/status") {
        let st = s.trim();
        if st == "Charging" || st == "Full" {
            return true;
        }
    }

    false
}

pub fn get_battery_capacity() -> u8 {
    fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(100)
}

/// Smooth, fluid electric arc animation when charger connects
pub fn anim_lightning_connect(restore_colors: &[String; 4]) {
    // Stage 1: Surge builds up on WASD
    let _ = set_4zones("80FFFF", "102040", "081020", "050810");
    thread::sleep(Duration::from_millis(90));

    // Stage 2: WASD surges to blinding electric white
    let _ = set_4zones("FFFFFF", "4090FF", "102040", "081020");
    thread::sleep(Duration::from_millis(110));

    // Stage 3: Electric wave cascades to Left cluster
    let _ = set_4zones("80E5FF", "FFFFFF", "4090FF", "102040");
    thread::sleep(Duration::from_millis(110));

    // Stage 4: Wave passes through Center cluster
    let _ = set_4zones("0099FF", "80E5FF", "FFFFFF", "4090FF");
    thread::sleep(Duration::from_millis(110));

    // Stage 5: Wave terminates on Right / Numpad with high voltage burst
    let _ = set_4zones("004488", "0099FF", "80E5FF", "FFFFFF");
    thread::sleep(Duration::from_millis(120));

    // Stage 6: Full keyboard plasma reverberation
    let _ = write_node("all", "00FFFF");
    thread::sleep(Duration::from_millis(90));
    let _ = write_node("all", "002244");
    thread::sleep(Duration::from_millis(70));
    let _ = write_node("all", "80E5FF");
    thread::sleep(Duration::from_millis(90));

    // Smoothly restore user's active colors
    let _ = set_4zones(&restore_colors[0], &restore_colors[1], &restore_colors[2], &restore_colors[3]);
}

/// Smooth amber/gold discharge sweep when charger disconnects
pub fn anim_disconnect_discharge(restore_colors: &[String; 4]) {
    // Stage 1: Initial power drop flash on right flank
    let _ = set_4zones("110800", "221000", "FF8800", "FFAA00");
    thread::sleep(Duration::from_millis(90));

    // Stage 2: Reverse wave sweeps through center
    let _ = set_4zones("221000", "FF8800", "FFAA00", "FF5500");
    thread::sleep(Duration::from_millis(90));

    // Stage 3: Wave sweeps through left cluster
    let _ = set_4zones("FF8800", "FFAA00", "FF5500", "882200");
    thread::sleep(Duration::from_millis(90));

    // Stage 4: Final ember settles on WASD
    let _ = set_4zones("FFAA00", "FF5500", "882200", "220500");
    thread::sleep(Duration::from_millis(100));

    let _ = write_node("all", "220500");
    thread::sleep(Duration::from_millis(70));

    // Smoothly restore user's active colors
    let _ = set_4zones(&restore_colors[0], &restore_colors[1], &restore_colors[2], &restore_colors[3]);
}
