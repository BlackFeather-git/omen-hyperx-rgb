use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::cava::{modulate_colors, CavaStream};
use crate::color::Color;
use crate::compositor::Compositor;
use crate::config::{pid_file, restore_last_static};
use crate::hw::{set_4zones, write_node};
use crate::ipc::{cleanup_socket, create_socket_listener, DaemonMsg, DaemonReply};
use crate::pacer::FramePacer;
use crate::power::{anim_disconnect_discharge, anim_lightning_connect, get_battery_capacity, is_ac_online};
use crate::session::SessionSentinel;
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

    let initial_colors = [
        Color::from_hex(&current_state.colors[0]).unwrap_or(Color::new(0, 0, 0)),
        Color::from_hex(&current_state.colors[1]).unwrap_or(Color::new(0, 0, 0)),
        Color::from_hex(&current_state.colors[2]).unwrap_or(Color::new(0, 0, 0)),
        Color::from_hex(&current_state.colors[3]).unwrap_or(Color::new(0, 0, 0)),
    ];
    let mut compositor = Compositor::new(&initial_colors);

    let mut prev_ac = is_ac_online();
    let mut in_low_battery_warning = false;

    let mut anim_t: f64 = 0.0;
    let mut silent_frames = 0usize;

    let pacer = FramePacer::new(30); // 30 FPS matched to ACPI EC bus bandwidth
    let mut last_power_check = Instant::now();
    let mut last_session_check = Instant::now();

    let mut sentinel = SessionSentinel::new();
    let mut lid_closed = false;
    let mut session_locked = false;
    let mut gamemode_active = false;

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
                                compositor.trigger_cross_fade();
                                current_state.mode = "static".to_string();
                                current_state.preset = preset;
                                current_state.colors = colors;
                                let _ = save_state(&current_state);
                                let reply = DaemonReply { ok: true, msg: "Cross-fading to static colors".to_string() };
                                let _ = writeln!(stream, "{}", serde_json::to_string(&reply).unwrap_or_default());
                            }
                            DaemonMsg::SetAnimated { preset } => {
                                compositor.trigger_cross_fade();
                                current_state.mode = "animated".to_string();
                                current_state.preset = preset;
                                anim_t = 0.0;
                                let _ = save_state(&current_state);
                                let reply = DaemonReply { ok: true, msg: "Cross-fading to animated preset".to_string() };
                                let _ = writeln!(stream, "{}", serde_json::to_string(&reply).unwrap_or_default());
                            }
                            DaemonMsg::SetCava { enabled } => {
                                current_state.cava_enabled = enabled;
                                if enabled {
                                    cava_stream = CavaStream::new().ok();
                                } else {
                                    cava_stream = None;
                                    compositor.trigger_cross_fade();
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

        // 2. Session & Hardware Sentinel Check (Lid, Lock Screen, GameMode)
        if last_session_check.elapsed() > Duration::from_millis(250) {
            last_session_check = Instant::now();
            let (is_closed, is_locked, is_game) = sentinel.poll_state();
            lid_closed = is_closed;
            session_locked = is_locked;
            gamemode_active = is_game;
        }

        // Lid Close Sentinel: Instant microsecond blackout if lid is shut
        if lid_closed {
            let _ = set_4zones("000000", "000000", "000000", "000000");
            thread::sleep(Duration::from_millis(150));
            continue;
        }

        // 3. Power Monitor Check (Layer 2 Transient Overrides)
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

        // --- PIPELINE COMPOSITING ---
        // Layer 0: Evaluate Base Lighting (Theme colors or wave)
        let base_colors = compositor.eval_layer_0(&current_state, anim_t);
        if current_state.mode == "animated" {
            anim_t += 0.03;
        }

        // Layer 1: Context Modifiers (Adaptive Non-Destructive Filters)
        let mut modifier_layer_1: Option<[Color; 4]> = None;

        if session_locked {
            // Lock Screen Modifier: 10% low-power ambient breathing of current palette
            let raw = (anim_t.sin() + 1.0) / 2.0;
            let factor = (0.02 + 0.12 * raw).powf(1.5);
            modifier_layer_1 = Some([
                base_colors[0].scale(factor),
                base_colors[1].scale(factor),
                base_colors[2].scale(factor),
                base_colors[3].scale(factor),
            ]);
        } else if gamemode_active {
            // GameMode Modifier: WASD boosted by +35%, peripheral zones softened by -50%
            modifier_layer_1 = Some([
                base_colors[0].boost_vibrancy(),
                base_colors[1].scale(0.50),
                base_colors[2].scale(0.50),
                base_colors[3].scale(0.50),
            ]);
        } else if current_state.cava_enabled {
            if let Some(ref mut stream) = cava_stream {
                if let Some(amplitudes) = stream.read_latest_frame() {
                    let is_silent = amplitudes[0] == 0 && amplitudes[1] == 0 && amplitudes[2] == 0 && amplitudes[3] == 0;
                    if is_silent {
                        silent_frames += 1;
                    } else {
                        silent_frames = 0;
                    }

                    if silent_frames < 45 {
                        let modulated_hex = modulate_colors(&base_colors, amplitudes);
                        modifier_layer_1 = Some([
                            Color::from_hex(&modulated_hex[0]).unwrap_or(base_colors[0]),
                            Color::from_hex(&modulated_hex[1]).unwrap_or(base_colors[1]),
                            Color::from_hex(&modulated_hex[2]).unwrap_or(base_colors[2]),
                            Color::from_hex(&modulated_hex[3]).unwrap_or(base_colors[3]),
                        ]);
                    }
                }
            }
        }

        // Layer 2: Render final composited frame (Cross-Fade interpolation + Dispatch)
        let final_frame = compositor.render(base_colors, modifier_layer_1, None);

        let _ = set_4zones(
            &final_frame[0].to_hex(),
            &final_frame[1].to_hex(),
            &final_frame[2].to_hex(),
            &final_frame[3].to_hex(),
        );

        pacer.tick();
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
