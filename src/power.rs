use std::fs;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::color::Color;
use crate::config::{restore_last_static, save_current_static};
use crate::hw::{set_4zones, write_node};

pub fn is_ac_online() -> bool {
    fs::read_to_string("/sys/class/power_supply/AC/online")
        .map(|s| s.trim() == "1")
        .unwrap_or(false)
}

pub fn get_battery_capacity() -> u8 {
    fs::read_to_string("/sys/class/power_supply/BAT0/capacity")
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
        .unwrap_or(100)
}

pub fn anim_lightning_connect() {
    // Stage 1: Initial high-voltage arc flash on WASD
    let _ = write_node("wasd", "FFFFFF");
    thread::sleep(Duration::from_millis(60));

    // Stage 2: Electric arc cascades WASD -> Left -> Center -> Right
    let _ = set_4zones("80FFFF", "FFFFFF", "00E5FF", "0066FF");
    thread::sleep(Duration::from_millis(60));

    let _ = set_4zones("00BFFF", "80FFFF", "FFFFFF", "00E5FF");
    thread::sleep(Duration::from_millis(60));

    let _ = set_4zones("0066FF", "00BFFF", "80FFFF", "FFFFFF");
    thread::sleep(Duration::from_millis(70));

    // Stage 3: Secondary bounce flash
    let _ = write_node("all", "00FFFF");
    thread::sleep(Duration::from_millis(70));
    let _ = write_node("all", "002244");
    thread::sleep(Duration::from_millis(60));
    let _ = write_node("all", "80FFFF");
    thread::sleep(Duration::from_millis(80));

    // Restore user's static colors
    restore_last_static();
}

pub fn anim_disconnect_discharge() {
    // Reverse amber/orange power discharge ripple: Right -> Center -> Left -> WASD
    let _ = set_4zones("221100", "442200", "FF8800", "FFAA00");
    thread::sleep(Duration::from_millis(60));

    let _ = set_4zones("442200", "FF8800", "FFAA00", "FF5500");
    thread::sleep(Duration::from_millis(60));

    let _ = set_4zones("FF8800", "FFAA00", "FF5500", "882200");
    thread::sleep(Duration::from_millis(60));

    let _ = set_4zones("FFAA00", "FF5500", "882200", "330000");
    thread::sleep(Duration::from_millis(80));

    let _ = write_node("all", "110000");
    thread::sleep(Duration::from_millis(60));

    // Restore user's static colors
    restore_last_static();
}

pub fn run_power_monitor_loop(running: Arc<AtomicBool>) -> io::Result<()> {
    let mut prev_ac = is_ac_online();
    let mut in_low_battery_mode = false;

    while running.load(Ordering::SeqCst) {
        let current_ac = is_ac_online();
        let capacity = get_battery_capacity();

        // Detect AC state transitions
        if !prev_ac && current_ac {
            // Charger Connected!
            if in_low_battery_mode {
                in_low_battery_mode = false;
            }
            anim_lightning_connect();
            prev_ac = current_ac;
            continue;
        } else if prev_ac && !current_ac {
            // Charger Disconnected!
            anim_disconnect_discharge();
            prev_ac = current_ac;
            continue;
        }

        // Handle Battery Discharge Warning Levels
        if !current_ac {
            if capacity <= 10 {
                // Critical Emergency: Solid Red
                let _ = write_node("all", "FF0000");
                in_low_battery_mode = true;
                thread::sleep(Duration::from_millis(400));
                continue;
            } else if capacity <= 15 {
                // Vibrant Pulsing Red
                in_low_battery_mode = true;
                let _ = write_node("all", "F44336");
                thread::sleep(Duration::from_millis(300));
                let _ = write_node("all", "440A06");
                thread::sleep(Duration::from_millis(300));
                continue;
            } else if capacity <= 20 {
                // Soft Light Red
                in_low_battery_mode = true;
                let _ = write_node("all", "EF9A9A");
                thread::sleep(Duration::from_millis(600));
                continue;
            } else if capacity <= 25 {
                // Warning Light Yellow
                in_low_battery_mode = true;
                let _ = write_node("all", "FFF176");
                thread::sleep(Duration::from_millis(600));
                continue;
            } else if in_low_battery_mode {
                // Battery recovered above 25% (or plugged in)
                in_low_battery_mode = false;
                restore_last_static();
            }
        } else if in_low_battery_mode {
            in_low_battery_mode = false;
            restore_last_static();
        }

        thread::sleep(Duration::from_millis(500));
    }

    Ok(())
}
