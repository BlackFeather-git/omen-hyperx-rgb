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

pub fn anim_lightning_connect(restore_colors: &[String; 4]) {
    // High-voltage electric arc flash: WASD bursts white
    let _ = write_node("wasd", "FFFFFF");
    thread::sleep(Duration::from_millis(70));

    // Electric arc cascades across zones 0 -> 1 -> 2 -> 3
    let _ = set_4zones("80FFFF", "FFFFFF", "00E5FF", "0066FF");
    thread::sleep(Duration::from_millis(70));

    let _ = set_4zones("00BFFF", "80FFFF", "FFFFFF", "00E5FF");
    thread::sleep(Duration::from_millis(70));

    let _ = set_4zones("0066FF", "00BFFF", "80FFFF", "FFFFFF");
    thread::sleep(Duration::from_millis(70));

    // Double arc pop
    let _ = write_node("all", "FFFFFF");
    thread::sleep(Duration::from_millis(50));
    let _ = write_node("all", "001133");
    thread::sleep(Duration::from_millis(50));
    let _ = write_node("all", "00FFFF");
    thread::sleep(Duration::from_millis(70));

    // Seamlessly restore current active colors
    let _ = set_4zones(&restore_colors[0], &restore_colors[1], &restore_colors[2], &restore_colors[3]);
}

pub fn anim_disconnect_discharge(restore_colors: &[String; 4]) {
    // Reverse amber/orange energy ripple: Right -> Center -> Left -> WASD
    let _ = set_4zones("221100", "442200", "FF8800", "FFAA00");
    thread::sleep(Duration::from_millis(60));

    let _ = set_4zones("442200", "FF8800", "FFAA00", "FF5500");
    thread::sleep(Duration::from_millis(60));

    let _ = set_4zones("FF8800", "FFAA00", "FF5500", "882200");
    thread::sleep(Duration::from_millis(60));

    let _ = set_4zones("FFAA00", "FF5500", "882200", "330000");
    thread::sleep(Duration::from_millis(70));

    let _ = write_node("all", "110000");
    thread::sleep(Duration::from_millis(50));

    // Seamlessly restore current active colors
    let _ = set_4zones(&restore_colors[0], &restore_colors[1], &restore_colors[2], &restore_colors[3]);
}
