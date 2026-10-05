use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::anim::{get_anim_frame, ANIM_PRESETS};
use crate::cava::{modulate_colors, CavaStream};
use crate::color::Color;
use crate::config::{pid_file, restore_last_static, save_current_static};
use crate::hw::{set_4zones, write_node};
use crate::power::{anim_disconnect_discharge, anim_lightning_connect, get_battery_capacity, is_ac_online};
use crate::state::{load_state, state_file, AppState};

pub fn run_unified_daemon(running: Arc<AtomicBool>) {
    let mut cava_stream: Option<CavaStream> = None;
    let mut last_state_check = Instant::now();
    let mut current_state = load_state();

    let mut prev_ac = is_ac_online();
    let mut in_low_battery_warning = false;

    let mut anim_t: f64 = 0.0;
    let mut silent_frames = 0usize;

    while running.load(Ordering::SeqCst) {
        // 1. Periodically check for state updates from CLI commands (every 200ms)
        if last_state_check.elapsed() > Duration::from_millis(200) {
            current_state = load_state();
            last_state_check = Instant::now();

            // Manage CAVA stream lifecycle
            if current_state.cava_enabled && cava_stream.is_none() {
                cava_stream = CavaStream::new().ok();
            } else if !current_state.cava_enabled && cava_stream.is_some() {
                cava_stream = None;
            }
        }

        // 2. Power Monitor Check (every 200ms)
        if current_state.power_enabled {
            let ac_now = is_ac_online();
            let capacity = get_battery_capacity();

            // AC State Transition: Charger plugged in
            if !prev_ac && ac_now {
                in_low_battery_warning = false;
                anim_lightning_connect(&current_state.colors);
                prev_ac = ac_now;
                continue;
            } else if prev_ac && !ac_now {
                // AC State Transition: Charger disconnected
                anim_disconnect_discharge(&current_state.colors);
                prev_ac = ac_now;
                continue;
            }

            // Low Battery Guards (when discharging on battery)
            if !ac_now {
                if capacity <= 10 {
                    let _ = write_node("all", "FF0000"); // Solid Critical Red
                    in_low_battery_warning = true;
                    thread::sleep(Duration::from_millis(300));
                    continue;
                } else if capacity <= 15 {
                    in_low_battery_warning = true;
                    let _ = write_node("all", "F44336");
                    thread::sleep(Duration::from_millis(300));
                    let _ = write_node("all", "330000");
                    thread::sleep(Duration::from_millis(300));
                    continue;
                } else if capacity <= 20 {
                    in_low_battery_warning = true;
                    let _ = write_node("all", "EF9A9A"); // Light Red
                    thread::sleep(Duration::from_millis(400));
                    continue;
                } else if capacity <= 25 {
                    in_low_battery_warning = true;
                    let _ = write_node("all", "FFF176"); // Warning Light Yellow
                    thread::sleep(Duration::from_millis(400));
                    continue;
                } else if in_low_battery_warning {
                    in_low_battery_warning = false;
                }
            } else if in_low_battery_warning {
                in_low_battery_warning = false;
            }
        }

        // 3. Compute Base Colors (Static vs Animated)
        let base_colors_hex = if current_state.mode == "animated" {
            get_anim_frame(&current_state.preset, anim_t)
        } else {
            current_state.colors.clone()
        };
        anim_t += 0.05;

        // 4. Audio Reactivity (CAVA Layer)
        if current_state.cava_enabled {
            if let Some(ref mut stream) = cava_stream {
                if let Some(amplitudes) = stream.read_latest_frame() {
                    let is_silent = amplitudes[0] == 0 && amplitudes[1] == 0 && amplitudes[2] == 0 && amplitudes[3] == 0;

                    if is_silent {
                        silent_frames += 1;
                    } else {
                        silent_frames = 0;
                    }

                    if silent_frames < 45 {
                        // Sound is active! Modulate the base colors dynamically to the beat!
                        let base_c = [
                            Color::from_hex(&base_colors_hex[0]).unwrap_or(Color::new(224, 179, 255)),
                            Color::from_hex(&base_colors_hex[1]).unwrap_or(Color::new(179, 107, 255)),
                            Color::from_hex(&base_colors_hex[2]).unwrap_or(Color::new(106, 44, 255)),
                            Color::from_hex(&base_colors_hex[3]).unwrap_or(Color::new(43, 15, 107)),
                        ];

                        let modulated = modulate_colors(&base_c, amplitudes);
                        let _ = set_4zones(&modulated[0], &modulated[1], &modulated[2], &modulated[3]);
                        thread::sleep(Duration::from_millis(16));
                        continue;
                    }
                }
            }
        }

        // 5. Default/Fallback: Render base colors (Static or Animation)
        let _ = set_4zones(
            &base_colors_hex[0],
            &base_colors_hex[1],
            &base_colors_hex[2],
            &base_colors_hex[3],
        );

        thread::sleep(Duration::from_millis(30));
    }

    restore_last_static();
}

pub fn start_daemon_if_needed() {
    if crate::config::is_anim_running().is_some() {
        return; // Already running
    }

    unsafe {
        let pid = libc::fork();
        if pid == 0 {
            libc::setsid();
            let my_pid = std::process::id();
            let _ = fs::write(pid_file(), format!("{}\n", my_pid));

            if let Ok(devnull) = fs::OpenOptions::new().read(true).write(true).open("/dev/null") {
                use std::os::unix::io::AsRawFd;
                let fd = devnull.as_raw_fd();
                libc::dup2(fd, 0);
                libc::dup2(fd, 1);
                libc::dup2(fd, 2);
            }

            let running = Arc::new(AtomicBool::new(true));
            let r_clone = running.clone();

            extern "C" fn sig_handler(_: libc::c_int) {
                restore_last_static();
                let _ = fs::remove_file(pid_file());
                std::process::exit(0);
            }

            libc::signal(libc::SIGTERM, sig_handler as *const () as usize);
            libc::signal(libc::SIGINT, sig_handler as *const () as usize);

            run_unified_daemon(r_clone);

            restore_last_static();
            let _ = fs::remove_file(pid_file());
            std::process::exit(0);
        }
    }
}
