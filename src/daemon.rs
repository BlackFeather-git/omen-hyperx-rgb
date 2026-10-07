use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::anim::get_anim_frame;
use crate::cava::{modulate_colors, CavaStream};
use crate::color::Color;
use crate::config::{pid_file, restore_last_static};
use crate::hw::{set_4zones, write_node};
use crate::ipc::{cleanup_socket, create_socket_listener, DaemonMsg, DaemonReply};
use crate::pacer::FramePacer;
use crate::power::{anim_disconnect_discharge, anim_lightning_connect, get_battery_capacity, is_ac_online};
use crate::state::{load_state, save_state};

pub fn run_unified_daemon(running: Arc<AtomicBool>) {
    let listener = match create_socket_listener() {
        Ok(l) => Some(l),
        Err(e) => {
            eprintln!("Warning: Failed to create IPC socket: {}", e);
            None
        }
    };

    let mut cava_stream: Option<CavaStream> = None;
    let mut current_state = load_state();
    if current_state.cava_enabled {
        cava_stream = CavaStream::new().ok();
    }

    let mut prev_ac = is_ac_online();
    let mut in_low_battery_warning = false;

    let mut anim_t: f64 = 0.0;
    let mut silent_frames = 0usize;

    let pacer = FramePacer::new(35); // 35 FPS monotonic pacing
    let mut last_power_check = Instant::now();

    while running.load(Ordering::SeqCst) {
        // 1. Instant Unix Domain Socket IPC (non-blocking, < 0.05ms)
        if let Some(ref l) = listener {
            if let Ok((mut stream, _)) = l.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if let Ok(_) = reader.read_line(&mut line) {
                    if let Ok(msg) = serde_json::from_str::<DaemonMsg>(&line) {
                        match msg {
                            DaemonMsg::SetStatic { colors, preset } => {
                                current_state.mode = "static".to_string();
                                current_state.preset = preset;
                                current_state.colors = colors.clone();
                                let _ = save_state(&current_state);
                                let _ = set_4zones(&colors[0], &colors[1], &colors[2], &colors[3]);
                                let reply = DaemonReply { ok: true, msg: "Static colors applied".to_string() };
                                let _ = writeln!(stream, "{}", serde_json::to_string(&reply).unwrap_or_default());
                            }
                            DaemonMsg::SetAnimated { preset } => {
                                current_state.mode = "animated".to_string();
                                current_state.preset = preset;
                                anim_t = 0.0;
                                let _ = save_state(&current_state);
                                let frame0 = get_anim_frame(&current_state.preset, 0.0);
                                let _ = set_4zones(&frame0[0], &frame0[1], &frame0[2], &frame0[3]);
                                let reply = DaemonReply { ok: true, msg: "Animated preset applied".to_string() };
                                let _ = writeln!(stream, "{}", serde_json::to_string(&reply).unwrap_or_default());
                            }
                            DaemonMsg::SetCava { enabled } => {
                                current_state.cava_enabled = enabled;
                                if enabled {
                                    cava_stream = CavaStream::new().ok();
                                } else {
                                    cava_stream = None;
                                    let _ = set_4zones(
                                        &current_state.colors[0],
                                        &current_state.colors[1],
                                        &current_state.colors[2],
                                        &current_state.colors[3],
                                    );
                                }
                                let _ = save_state(&current_state);
                                let reply = DaemonReply { ok: true, msg: "CAVA state updated".to_string() };
                                let _ = writeln!(stream, "{}", serde_json::to_string(&reply).unwrap_or_default());
                            }
                            DaemonMsg::SetPower { enabled } => {
                                current_state.power_enabled = enabled;
                                let _ = save_state(&current_state);
                                let reply = DaemonReply { ok: true, msg: "Power monitor updated".to_string() };
                                let _ = writeln!(stream, "{}", serde_json::to_string(&reply).unwrap_or_default());
                            }
                            DaemonMsg::Stop => {
                                let reply = DaemonReply { ok: true, msg: "Stopping daemon".to_string() };
                                let _ = writeln!(stream, "{}", serde_json::to_string(&reply).unwrap_or_default());
                                running.store(false, Ordering::SeqCst);
                                break;
                            }
                            DaemonMsg::Ping => {
                                let reply = DaemonReply { ok: true, msg: "pong".to_string() };
                                let _ = writeln!(stream, "{}", serde_json::to_string(&reply).unwrap_or_default());
                            }
                        }
                    }
                }
            }
        }

        // 2. Power Monitor Check (every 200ms)
        if current_state.power_enabled && last_power_check.elapsed() > Duration::from_millis(200) {
            last_power_check = Instant::now();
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
                    let _ = write_node("all", "FF0000"); // Solid Intense Pure Red
                    in_low_battery_warning = true;
                    thread::sleep(Duration::from_millis(300));
                    continue;
                } else if capacity <= 15 {
                    in_low_battery_warning = true;
                    let _ = write_node("all", "FF1100"); // Deep Crimson Pulse
                    thread::sleep(Duration::from_millis(300));
                    let _ = write_node("all", "220000");
                    thread::sleep(Duration::from_millis(300));
                    continue;
                } else if capacity <= 20 {
                    in_low_battery_warning = true;
                    let _ = write_node("all", "FF3300"); // Fiery Blood Orange / Red (No Blue wash)
                    thread::sleep(Duration::from_millis(400));
                    continue;
                } else if capacity <= 25 {
                    in_low_battery_warning = true;
                    let _ = write_node("all", "FFAA00"); // Vivid Warning Amber Gold
                    thread::sleep(Duration::from_millis(400));
                    continue;
                } else if in_low_battery_warning {
                    in_low_battery_warning = false;
                }
            } else if in_low_battery_warning {
                in_low_battery_warning = false;
            }
        }

        // 3. Audio Reactivity (CAVA Layer)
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
                        let base_colors_hex = if current_state.mode == "animated" {
                            get_anim_frame(&current_state.preset, anim_t)
                        } else {
                            current_state.colors.clone()
                        };
                        anim_t += 0.05;

                        let base_c = [
                            Color::from_hex(&base_colors_hex[0]).unwrap_or(Color::new(224, 179, 255)),
                            Color::from_hex(&base_colors_hex[1]).unwrap_or(Color::new(179, 107, 255)),
                            Color::from_hex(&base_colors_hex[2]).unwrap_or(Color::new(106, 44, 255)),
                            Color::from_hex(&base_colors_hex[3]).unwrap_or(Color::new(43, 15, 107)),
                        ];

                        let modulated = modulate_colors(&base_c, amplitudes);
                        let _ = set_4zones(&modulated[0], &modulated[1], &modulated[2], &modulated[3]);
                        pacer.tick();
                        continue;
                    }
                }
            }
        }

        // 4. Render Base Colors (Animated vs Static)
        if current_state.mode == "animated" {
            let frame = get_anim_frame(&current_state.preset, anim_t);
            anim_t += 0.05;
            let _ = set_4zones(&frame[0], &frame[1], &frame[2], &frame[3]);
            pacer.tick();
        } else {
            // In static mode with no CAVA modulation, sleep longer or wait on pacer
            thread::sleep(Duration::from_millis(50));
        }
    }

    cleanup_socket();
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
                cleanup_socket();
                restore_last_static();
                let _ = fs::remove_file(pid_file());
                std::process::exit(0);
            }

            libc::signal(libc::SIGTERM, sig_handler as *const () as usize);
            libc::signal(libc::SIGINT, sig_handler as *const () as usize);

            run_unified_daemon(r_clone);

            cleanup_socket();
            restore_last_static();
            let _ = fs::remove_file(pid_file());
            std::process::exit(0);
        }
    }
}
