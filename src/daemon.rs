use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::cava::{modulate_colors, CavaFrame, CavaStream};
use crate::color::Color;
use crate::compositor::Compositor;
use crate::config::pid_file;
use crate::hw::write_zones_atomic;
use crate::ipc::{
    check_peer_credentials, cleanup_socket, create_socket_listener, DaemonMsg, DaemonReply,
    IpcEnvelope, IPC_PROTOCOL_VERSION,
};
use crate::pacer::FramePacer;
use crate::power::{
    anim_disconnect_discharge, anim_lightning_connect, get_battery_capacity, is_ac_online,
};
use crate::session::SessionSentinel;
use crate::state::{load_state, save_state};

static SIGNAL_RECEIVED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_termination_signal(_: libc::c_int) {
    // Async-signal-safe: only flip atomic flag; main loop performs clean teardown.
    SIGNAL_RECEIVED.store(true, Ordering::SeqCst);
}

pub fn run_unified_daemon(running: Arc<AtomicBool>) {
    SIGNAL_RECEIVED.store(false, Ordering::SeqCst);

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

    let hw_zones = crate::hw::read_all_zones().unwrap_or_default();
    let initial_colors = [
        Color::from_hex(&hw_zones[0]).unwrap_or_else(|_| Color::from_hex(&current_state.colors[0]).unwrap_or(Color::BLACK)),
        Color::from_hex(&hw_zones[1]).unwrap_or_else(|_| Color::from_hex(&current_state.colors[1]).unwrap_or(Color::BLACK)),
        Color::from_hex(&hw_zones[2]).unwrap_or_else(|_| Color::from_hex(&current_state.colors[2]).unwrap_or(Color::BLACK)),
        Color::from_hex(&hw_zones[3]).unwrap_or_else(|_| Color::from_hex(&current_state.colors[3]).unwrap_or(Color::BLACK)),
    ];
    let mut compositor = Compositor::new(&initial_colors);
    // Smooth liquid OKLCH cross-fade from whatever is physically on the keyboard (e.g. boot secondary light)
    compositor.trigger_cross_fade(&initial_colors);
    let mut last_dispatched: [Color; 4] = initial_colors;

    let mut prev_ac = is_ac_online();
    let mut battery_cap = get_battery_capacity();
    let mut in_low_battery_warning = false;

    let mut anim_t: f64 = 0.0;
    let mut last_frame_tick = Instant::now();

    let mut pacer = FramePacer::new(30);
    let mut last_power_check = Instant::now();
    let mut last_session_check = Instant::now();

    let mut sentinel = SessionSentinel::new();
    let mut session_state = sentinel.poll_state();
    let mut prev_session_state = session_state;
    let mut lid_blacked_out = false;

    let mut writes_counter: usize = 0;
    let mut last_telemetry_check = Instant::now();
    let mut measured_write_rate: usize = 0;

    while running.load(Ordering::SeqCst) && !SIGNAL_RECEIVED.load(Ordering::SeqCst) {
        // 1. Drain all queued Unix Domain Socket IPC connections (< 0.05ms non-blocking)
        if let Some(ref l) = listener {
            while let Ok((mut stream, _)) = l.accept() {
                if check_peer_credentials(&stream).is_err() {
                    // Silently drop unauthorized connections
                    continue;
                }
                let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(50)));
                let mut reader = BufReader::new((&stream).take(2048));
                let mut line = String::new();
                if reader.read_line(&mut line).is_ok() && !line.is_empty() {
                    let maybe_msg =
                        if let Ok(envelope) = serde_json::from_str::<IpcEnvelope>(&line) {
                            if envelope.version != IPC_PROTOCOL_VERSION {
                                let reply = DaemonReply {
                                    ok: false,
                                    msg: format!(
                                        "Protocol version mismatch: expected {}, got {}",
                                        IPC_PROTOCOL_VERSION, envelope.version
                                    ),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                                None
                            } else {
                                Some(envelope.msg)
                            }
                        } else if let Ok(legacy_msg) = serde_json::from_str::<DaemonMsg>(&line) {
                            Some(legacy_msg)
                        } else {
                            None
                        };

                    if let Some(msg) = maybe_msg {
                        match msg {
                            DaemonMsg::SetStatic { colors, preset } => {
                                compositor.trigger_cross_fade(&last_dispatched);
                                current_state.mode = "static".to_string();
                                current_state.preset = preset;
                                current_state.colors = colors;
                                let _ = save_state(&current_state);
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: "Cross-fading to static colors".to_string(),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                            }
                            DaemonMsg::SetAnimated { preset } => {
                                compositor.trigger_cross_fade(&last_dispatched);
                                current_state.mode = "animated".to_string();
                                current_state.preset = preset;
                                anim_t = 0.0;
                                last_frame_tick = Instant::now();
                                let _ = save_state(&current_state);
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: "Cross-fading to animated preset".to_string(),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                            }
                            DaemonMsg::SetCava { enabled } => {
                                current_state.cava_enabled = enabled;
                                if enabled {
                                    cava_stream = CavaStream::new().ok();
                                } else {
                                    cava_stream = None;
                                    compositor.trigger_cross_fade(&last_dispatched);
                                }
                                let _ = save_state(&current_state);
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: "CAVA state updated".to_string(),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                            }
                            DaemonMsg::SetPower { enabled } => {
                                current_state.power_enabled = enabled;
                                if !enabled && in_low_battery_warning {
                                    in_low_battery_warning = false;
                                    compositor.trigger_cross_fade(&last_dispatched);
                                }
                                let _ = save_state(&current_state);
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: "Power monitor updated".to_string(),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                            }
                            DaemonMsg::SetLocked { locked } => {
                                session_state.locked = locked;
                                prev_session_state.locked = !locked;
                                sentinel.set_explicit_lock(locked);
                                let current_disp = compositor.last_rendered;
                                compositor.trigger_cross_fade(&current_disp);
                                last_dispatched = [Color::new(1, 2, 3); 4];
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: if locked {
                                        "Switched to Lock Screen theme".to_string()
                                    } else {
                                        "Restored active desktop colors".to_string()
                                    },
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                            }
                            DaemonMsg::ForceRestore => {
                                current_state = load_state();
                                if current_state.cava_enabled && cava_stream.is_none() {
                                    cava_stream = CavaStream::new().ok();
                                }
                                let current_disp = compositor.last_rendered;
                                compositor.trigger_cross_fade(&current_disp);
                                last_dispatched = [Color::new(1, 2, 3); 4];
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: "Restored active preset to hardware".to_string(),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                            }
                            DaemonMsg::GetTelemetry => {
                                let duty = (measured_write_rate as f64 * 10.8 / 1000.0) * 100.0;
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: format!(
                                        "{} writes/sec ({:.1}% EC duty cycle)",
                                        measured_write_rate, duty
                                    ),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                            }
                            DaemonMsg::Stop => {
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: "Stopping daemon".to_string(),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                                running.store(false, Ordering::SeqCst);
                                break;
                            }
                            DaemonMsg::Ping => {
                                let reply = DaemonReply {
                                    ok: true,
                                    msg: "pong".to_string(),
                                };
                                let _ = writeln!(
                                    stream,
                                    "{}",
                                    serde_json::to_string(&reply).unwrap_or_default()
                                );
                            }
                        }
                    }
                }
            }
        }

        if !running.load(Ordering::SeqCst) || SIGNAL_RECEIVED.load(Ordering::SeqCst) {
            break;
        }

        // 2. Session & Hardware Sentinel Check (Lid, Lock Screen, GameMode)
        if last_session_check.elapsed() >= Duration::from_millis(100) {
            last_session_check = Instant::now();
            session_state = sentinel.poll_state();

            // Trigger smooth cross-fade when entering/exiting Lock Screen or GameMode
            if session_state.locked != prev_session_state.locked
                || session_state.gamemode != prev_session_state.gamemode
            {
                last_dispatched = [Color::new(1, 2, 3); 4];
                compositor.trigger_cross_fade(&last_dispatched);
                prev_session_state = session_state;
            }
        }

        // Lid Close Sentinel: Latched microsecond blackout if lid is shut
        if session_state.lid_closed {
            if !lid_blacked_out {
                let blackout = [Color::BLACK; 4];
                let _ = write_zones_atomic(&blackout);
                lid_blacked_out = true;
                last_dispatched = blackout;
            }
            thread::sleep(Duration::from_millis(250));
            last_frame_tick = Instant::now();
            session_state = sentinel.poll_state();
            continue;
        } else if lid_blacked_out {
            lid_blacked_out = false;
            last_frame_tick = Instant::now();
            compositor.trigger_cross_fade(&[Color::BLACK; 4]);
        }

        // 3. Power & Battery Check (Always keep `prev_ac` fresh for Adaptive Frame Pacer!)
        if last_power_check.elapsed() >= Duration::from_millis(250) {
            last_power_check = Instant::now();
            let ac_now = is_ac_online();
            battery_cap = get_battery_capacity();

            if current_state.power_enabled {
                if !prev_ac && ac_now {
                    in_low_battery_warning = false;
                    let return_colors = if current_state.mode == "animated" {
                        crate::anim::get_anim_frame(&current_state.preset, anim_t)
                    } else {
                        current_state.colors.clone()
                    };
                    anim_lightning_connect(&return_colors);
                    prev_ac = ac_now;
                    last_frame_tick = Instant::now();
                    last_dispatched = [Color::new(1, 2, 3); 4];
                    continue;
                } else if prev_ac && !ac_now {
                    let return_colors = if current_state.mode == "animated" {
                        crate::anim::get_anim_frame(&current_state.preset, anim_t)
                    } else {
                        current_state.colors.clone()
                    };
                    anim_disconnect_discharge(&return_colors);
                    prev_ac = ac_now;
                    last_frame_tick = Instant::now();
                    last_dispatched = [Color::new(1, 2, 3); 4];
                    continue;
                }
            }
            prev_ac = ac_now;
        }

        // Adaptive Dynamic Frame Pacer:
        // - Lock screen ambient breathing: 10 FPS (saves battery & EC cycles)
        // - CAVA Audio Reactive sync: ALWAYS 30 FPS (real-time zero-lag beat synchronization)
        // - On battery discharging: 15 FPS (halves EC workload)
        // - On AC connected: 30 FPS
        let target_fps = if session_state.locked {
            10
        } else if current_state.cava_enabled {
            30
        } else if !prev_ac {
            15
        } else {
            30
        };
        pacer.set_fps(target_fps);

        // Advance `anim_t` using real wall-clock delta time so animation velocity stays
        // identical at 10, 15, or 30 FPS (0.03 rad @ 30 FPS == 0.90 rad/sec).
        let now = Instant::now();
        let raw_elapsed = now.saturating_duration_since(last_frame_tick).as_secs_f64();

        // Detect wake from sleep / system suspend (more than 1.5 seconds elapsed)
        if raw_elapsed > 1.5 {
            if let Ok(hw) = crate::hw::read_all_zones() {
                let physical = [
                    Color::from_hex(&hw[0]).unwrap_or(Color::BLACK),
                    Color::from_hex(&hw[1]).unwrap_or(Color::BLACK),
                    Color::from_hex(&hw[2]).unwrap_or(Color::BLACK),
                    Color::from_hex(&hw[3]).unwrap_or(Color::BLACK),
                ];
                last_dispatched = physical;
                compositor.trigger_cross_fade(&physical);
            } else {
                last_dispatched = [Color::new(1, 2, 3); 4];
            }
            session_state = sentinel.poll_state();
            prev_session_state = session_state;
        }

        let dt = raw_elapsed.min(0.25);
        last_frame_tick = now;
        anim_t = (anim_t + dt * 0.90).rem_euclid(1_000_000.0);

        // --- PIPELINE COMPOSITING ---
        // Layer 0: Evaluate Base Lighting (Theme colors or wave)
        let base_colors = compositor.eval_layer_0(&current_state, anim_t);

        // Layer 1: Context Modifiers (Adaptive Non-Destructive Filters)
        let mut modifier_layer_1: Option<[Color; 4]> = None;

        if session_state.locked {
            // Lock Screen Theme Adaptation: Load active SDDM / Lockscreen theme palette
            let lock_theme = crate::sddm::detect_sddm_theme().unwrap_or_else(|| "slytherin-legacy".to_string());
            let lock_palette = crate::sddm::get_sddm_palette(&lock_theme);
            // Ambient breathing (75% - 100% luminance pulse) matching the lockscreen aesthetic
            let raw = ((anim_t * 1.2).sin() + 1.0) * 0.5;
            let factor = 0.75 + 0.25 * raw;
            modifier_layer_1 = Some([
                lock_palette[0].scale(factor),
                lock_palette[1].scale(factor),
                lock_palette[2].scale(factor),
                lock_palette[3].scale(factor),
            ]);
        } else if session_state.gamemode {
            // GameMode Modifier: WASD boosted by vibrancy, peripheral zones softened by -50%
            modifier_layer_1 = Some([
                base_colors[0].boost_vibrancy(),
                base_colors[1].scale(0.50),
                base_colors[2].scale(0.50),
                base_colors[3].scale(0.50),
            ]);
        } else if current_state.cava_enabled {
            if let Some(ref mut stream) = cava_stream {
                match stream.read_latest_frame() {
                    CavaFrame::Fresh(wave) | CavaFrame::Stale(wave) => {
                        modifier_layer_1 = Some(modulate_colors(&base_colors, wave));
                    }
                    CavaFrame::Ended => {
                        cava_stream = None;
                        compositor.trigger_cross_fade(&last_dispatched);
                    }
                }
            }
        }

        // Layer 2: Non-blocking Low-Battery Emergency Overlay (no thread::sleep stalls!)
        let mut overlay_layer_2: Option<[Color; 4]> = None;
        if current_state.power_enabled && !prev_ac && battery_cap <= 25 {
            in_low_battery_warning = true;
            let warn_col = if battery_cap <= 10 {
                Color::new(0xFF, 0x00, 0x00) // Solid Intense Pure Red
            } else if battery_cap <= 15 {
                // Smooth 2Hz urgent crimson pulse without stalling the event loop
                let pulse = ((anim_t * 12.0).sin() + 1.0) * 0.5;
                Color::lerp(Color::new(0x22, 0x00, 0x00), Color::new(0xFF, 0x11, 0x00), pulse)
            } else if battery_cap <= 20 {
                Color::new(0xFF, 0x33, 0x00) // Fiery Blood Orange
            } else {
                Color::new(0xFF, 0xAA, 0x00) // Vivid Warning Amber Gold
            };
            overlay_layer_2 = Some([warn_col; 4]);
        } else if in_low_battery_warning {
            in_low_battery_warning = false;
            compositor.trigger_cross_fade(&last_dispatched);
        }

        if last_telemetry_check.elapsed() >= Duration::from_secs(1) {
            measured_write_rate = writes_counter;
            writes_counter = 0;
            last_telemetry_check = Instant::now();
        }

        // Render final composited frame (Layer 0 -> Layer 1 -> Layer 2 -> Cross-Fade)
        let final_frame = compositor.render(base_colors, modifier_layer_1, overlay_layer_2);

        // Dirty-Zone Suppression: Skip hardware WMI write if frame is identical to last commit
        if final_frame != last_dispatched {
            let _ = write_zones_atomic(&final_frame);
            last_dispatched = final_frame;
            writes_counter += 1;
        }

        pacer.tick();
    }

    cleanup_socket();
    // On daemon shutdown/exit: leave hardware in a clean steady state matching active state
    let _ = crate::hw::set_4zones(
        &current_state.colors[0],
        &current_state.colors[1],
        &current_state.colors[2],
        &current_state.colors[3],
    );
    let _ = fs::remove_file(pid_file());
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

            libc::signal(
                libc::SIGTERM,
                handle_termination_signal as *const () as libc::sighandler_t,
            );
            libc::signal(
                libc::SIGINT,
                handle_termination_signal as *const () as libc::sighandler_t,
            );

            run_unified_daemon(running);
            std::process::exit(0);
        }
    }
}