mod anim;
mod cava;
mod color;
mod compositor;
mod config;
mod daemon;
mod harmonizer;
mod hw;
mod ipc;
mod pacer;
mod power;
mod presets;
mod session;
mod state;

use std::env;
use std::process;

use anim::ANIM_PRESETS;
use color::Color;
use config::{is_anim_running, save_current_static, save_user_preset, stop_animation};
use daemon::start_daemon_if_needed;
use harmonizer::{HarmonyMode, PaletteHarmonizer};
use hw::{is_driver_loaded, read_all_zones, set_4zones, write_node};
use ipc::{send_daemon_msg, DaemonMsg};
use presets::get_all_static_presets;
use state::{load_state, save_state};

fn print_status() {
    if !is_driver_loaded() {
        eprintln!("Error: /sys/devices/platform/omen-hyperx-rgb not found.");
        eprintln!("Is the omen_hyperx_rgb kernel module loaded?");
        process::exit(1);
    }

    let pid = is_anim_running();
    let st = load_state();

    let daemon_str = if let Some(p) = pid {
        format!("\x1b[1;32mRunning (PID {})\x1b[0m", p)
    } else {
        "\x1b[1;30mIdle (Direct Static Mode)\x1b[0m".to_string()
    };

    let cava_str = if st.cava_enabled {
        "\x1b[1;32mActive (Zero-Lag FFT)\x1b[0m"
    } else {
        "\x1b[1;30mDisabled\x1b[0m"
    };

    let power_str = if st.power_enabled {
        "\x1b[1;32mActive (Lightning & Low-Battery Guard)\x1b[0m"
    } else {
        "\x1b[1;30mDisabled\x1b[0m"
    };

    let zones = read_all_zones().unwrap_or_else(|_| [
        "000000".to_string(),
        "000000".to_string(),
        "000000".to_string(),
        "000000".to_string(),
    ]);

    let c0 = Color::from_hex(&zones[0]).unwrap_or(Color::new(0, 0, 0));
    let c1 = Color::from_hex(&zones[1]).unwrap_or(Color::new(0, 0, 0));
    let c2 = Color::from_hex(&zones[2]).unwrap_or(Color::new(0, 0, 0));
    let c3 = Color::from_hex(&zones[3]).unwrap_or(Color::new(0, 0, 0));

    let ac = if power::is_ac_online() { "AC Connected (⚡)" } else { "Battery (🔋)" };
    let bat = power::get_battery_capacity();

    let telemetry_str = if pid.is_some() {
        if let Ok(reply) = send_daemon_msg(&DaemonMsg::GetTelemetry) {
            format!("\x1b[1;33m{}\x1b[0m", reply.msg)
        } else {
            "N/A".to_string()
        }
    } else {
        "0 writes/sec (0.0% EC duty cycle - Idle)".to_string()
    };

    println!("\x1b[1;36m=== HP OMEN / HyperX 4-Zone RGB Keyboard (Rust v3.0) ===\x1b[0m");
    println!("  \x1b[1mUnified Daemon:     \x1b[0m {}", daemon_str);
    println!("  \x1b[1mActive Preset/Mode: \x1b[0m {} ({})", st.preset, st.mode);
    println!("  \x1b[1mCAVA Audio Sync:    \x1b[0m {}", cava_str);
    println!("  \x1b[1mPower Monitor:      \x1b[0m {}", power_str);
    println!("  \x1b[1mHardware Power:     \x1b[0m {} - {}%", ac, bat);
    println!("  \x1b[1mEC Bus Telemetry:   \x1b[0m {}", telemetry_str);
    println!("  \x1b[1mHardware Backlight: \x1b[0m Fn + F9 toggled (Off -> 50% -> 100%)");
    println!("  \x1b[1mZone 0 (WASD):      \x1b[0m {} {}", c0.to_ansi_block(), c0);
    println!("  \x1b[1mZone 1 (Left):      \x1b[0m {} {}", c1.to_ansi_block(), c1);
    println!("  \x1b[1mZone 2 (Center):    \x1b[0m {} {}", c2.to_ansi_block(), c2);
    println!("  \x1b[1mZone 3 (Right):     \x1b[0m {} {}", c3.to_ansi_block(), c3);
}

fn print_help() {
    let builtin_static: Vec<&str> = presets::BUILTIN_STATIC.iter().map(|(n, _)| *n).collect();
    let mut custom_static: Vec<String> = config::load_user_static_presets().into_keys().collect();
    custom_static.sort();

    let user_anims = config::load_all_user_presets();
    let mut custom_anims: Vec<String> = user_anims
        .into_iter()
        .filter_map(|(k, v)| if matches!(v, config::UserPresetValue::Animated { .. }) { Some(k) } else { None })
        .collect();
    custom_anims.sort();

    let custom_static_str = if custom_static.is_empty() { "none".to_string() } else { custom_static.join(", ") };
    let custom_anims_str = if custom_anims.is_empty() { "none".to_string() } else { custom_anims.join(", ") };

    println!(
        r#"hyperx-rgb 3.0 (Rust) - Unified Dynamic 4-Zone RGB Controller

Usage:
  hyperx-rgb status                   Show live RGB status, CAVA sync, & battery telemetry
  hyperx-rgb list                     Browse all presets in an interactive scrollable color catalog
  hyperx-rgb restore                  Instantly restore active state (< 1ms, for sleep hook)
  hyperx-rgb all <hex>                Set all zones to solid color
  hyperx-rgb wasd <hex>               Set WASD keys (Zone 0)
  hyperx-rgb left <hex>               Set Left cluster (Zone 1)
  hyperx-rgb center <hex>             Set Center cluster (Zone 2)
  hyperx-rgb right <hex>              Set Right / Numpad (Zone 3)
  hyperx-rgb <z0> <z1> <z2> <z3>      Set all 4 zones directly
  hyperx-rgb preset <name>            Apply static or animated preset
  hyperx-rgb gen <mode> <hex>         Ephemeral Algorithmic Generator (analog, comp, triad, split)
  hyperx-rgb save <name>              Save current colors as custom user preset

Dynamic Audio & Power Features:
  hyperx-rgb cava                     Toggle Zero-Lag CAVA Audio Reactivity ON (pulses active preset)
  hyperx-rgb cava stop                Turn off audio reactivity (returns to steady preset)
  hyperx-rgb monitor [on|off]         Toggle AC Lightning & Battery Guard
  hyperx-rgb stop                     Stop daemon & return to static mode

Hardware Control:
  Fn + F9 (or F9 with Fn-Lock)        Physical hardware brightness toggle (Off -> 50% -> 100%)

Static Presets:
  Built-in:   {}
  Custom:     {}

Animated Presets:
  Waves:      violet-wave, neon-stream, center-ripple, cyber-wave, matrix-rain, fire-pulse, aurora, rainbow-wave
  Breathing:  breathe-violet, breathe-fuchsia, solar-flare, heartbeat
  Beams:      knight-rider, ping-pong
  Custom:     {}

Examples:
  hyperx-rgb midnight-violet          # Set favorite static palette
  hyperx-rgb animate neon-stream      # Set continuous cyber cyan/violet/magenta stream
  hyperx-rgb animate center-ripple    # Set radial ripple pulsing outward from Center
  hyperx-rgb animate heartbeat        # Set rhythmic EKG cardiac double-pulse
  hyperx-rgb animate solar-flare      # Set molten amber-gold breathing
  hyperx-rgb gen triad 7B1FA2         # Procedural ephemeral harmonious generation
  hyperx-rgb cava                     # Enable zero-lag audio visualizer over active colors
  hyperx-rgb cava stop                # Stop audio sync, keep steady lighting
"#,
        builtin_static.join(", "),
        custom_static_str,
        custom_anims_str
    );
}

fn print_presets_catalog() {
    let mut out = String::new();
    out.push_str("\x1b[1;36m=== HP OMEN / HyperX RGB Preset Catalog ===\x1b[0m\n\n");

    // 1. Built-in Static Presets
    out.push_str("\x1b[1;35m┌── 🎨 SIGNATURE STATIC PRESETS ──────────────────────────────────────────────┐\x1b[0m\n");
    for (name, p) in presets::BUILTIN_STATIC {
        let c_wasd = Color::from_hex(p.wasd).unwrap_or(Color::new(0, 0, 0));
        let c_left = Color::from_hex(p.left).unwrap_or(Color::new(0, 0, 0));
        let c_center = Color::from_hex(p.center).unwrap_or(Color::new(0, 0, 0));
        let c_right = Color::from_hex(p.right).unwrap_or(Color::new(0, 0, 0));

        let blocks = format!(
            "{}{}{}{}",
            c_wasd.to_ansi_block(),
            c_left.to_ansi_block(),
            c_center.to_ansi_block(),
            c_right.to_ansi_block()
        );
        out.push_str(&format!(
            "  \x1b[1m{:<18}\x1b[0m {}  \x1b[2m#{:<6} #{:<6} #{:<6} #{:<6}\x1b[0m\n",
            name, blocks, p.wasd, p.left, p.center, p.right
        ));
    }

    // 2. Custom User Static Presets
    let user_statics = config::load_user_static_presets();
    if !user_statics.is_empty() {
        let mut sorted_keys: Vec<_> = user_statics.keys().collect();
        sorted_keys.sort();
        out.push_str("\n\x1b[1;34m┌── 👤 CUSTOM USER STATIC PRESETS (~/.config/hyperx-rgb/presets.json) ───────┐\x1b[0m\n");
        for k in sorted_keys {
            let cols = &user_statics[k];
            let c0 = Color::from_hex(&cols[0]).unwrap_or(Color::new(0, 0, 0));
            let c1 = Color::from_hex(&cols[1]).unwrap_or(Color::new(0, 0, 0));
            let c2 = Color::from_hex(&cols[2]).unwrap_or(Color::new(0, 0, 0));
            let c3 = Color::from_hex(&cols[3]).unwrap_or(Color::new(0, 0, 0));
            let blocks = format!(
                "{}{}{}{}",
                c0.to_ansi_block(),
                c1.to_ansi_block(),
                c2.to_ansi_block(),
                c3.to_ansi_block()
            );
            out.push_str(&format!(
                "  \x1b[1m{:<18}\x1b[0m {}  \x1b[2m#{:<6} #{:<6} #{:<6} #{:<6}\x1b[0m\n",
                k, blocks, cols[0], cols[1], cols[2], cols[3]
            ));
        }
    }

    // 3. Built-in Animated Presets
    out.push_str("\n\x1b[1;32m┌── 🌊 BUILT-IN KINEMATIC ANIMATIONS ────────────────────────────────────────┐\x1b[0m\n");
    let builtin_descriptions = [
        ("violet-wave", "wave [LTR]", "Traveling purple cascade across 4 physical zones"),
        ("neon-stream", "wave [LTR]", "Electric Cyan -> Royal Violet -> Cyber Magenta stream"),
        ("center-ripple", "wave [radial]", "Outward radial ripple expanding from Center cluster"),
        ("cyber-wave", "wave [LTR]", "Cyan to hot pink smooth spatial oscillation"),
        ("matrix-rain", "wave [LTR]", "Digital rain cascade in matrix emerald"),
        ("fire-pulse", "wave [LTR]", "Traveling molten ember fire cascade"),
        ("aurora", "wave [LTR]", "Arctic borealis multi-hue color wash"),
        ("rainbow-wave", "wave [procedural]", "Continuous 360-degree HSV spectrum traveling wave"),
        ("breathe-violet", "breathe", "Stevens' law power-gamma breathing in royal purple"),
        ("breathe-fuchsia", "breathe", "Stevens' law power-gamma breathing in neon fuchsia"),
        ("solar-flare", "breathe", "Molten amber-gold organic Stevens' breathing"),
        ("heartbeat", "pulse [EKG]", "Cardiac lub-dub double-pulse with resting diastole"),
        ("knight-rider", "beam [oscillate]", "Pure scarlet oscillating laser beam"),
        ("ping-pong", "beam [oscillate]", "Cyan neon oscillating spatial pulse"),
    ];
    for (name, kind, desc) in builtin_descriptions {
        out.push_str(&format!(
            "  \x1b[1m{:<18}\x1b[0m \x1b[33m{:<18}\x1b[0m {}\n",
            name, kind, desc
        ));
    }

    // 4. Custom User Animated Presets
    let all_user = config::load_all_user_presets();
    let mut custom_anims = Vec::new();
    for (k, v) in all_user {
        if let config::UserPresetValue::Animated {
            anim_type,
            colors,
            speed: _,
            direction,
            curve,
            color_space,
            floor: _,
            blend: _,
            secondary,
            keyframes,
        } = v {
            custom_anims.push((k, anim_type, colors, direction, curve, color_space, secondary, keyframes));
        }
    }
    if !custom_anims.is_empty() {
        custom_anims.sort_by(|a, b| a.0.cmp(&b.0));
        out.push_str("\n\x1b[1;35m┌── 🦋 CUSTOM ANIMATIONS & CHOREOGRAPHIES (~/.config/hyperx-rgb/presets.json) ┐\x1b[0m\n");
        for (name, anim_type, cols, dir, curve, color_space, sec, kfs) in custom_anims {
            let oklch_tag = if color_space.as_deref().map(|s| s.eq_ignore_ascii_case("oklch")).unwrap_or(false) {
                " (OKLCH)"
            } else {
                ""
            };
            let type_str = if anim_type == "wave" {
                let dir_s = dir.as_deref().unwrap_or("ltr").to_uppercase();
                let curve_s = curve.as_deref().unwrap_or("linear");
                let sec_tag = if sec.is_some() { "+dual" } else { "" };
                format!("wave [{}: {}{}{}]", dir_s, curve_s, sec_tag, oklch_tag)
            } else if anim_type == "breathe" {
                let count = cols.as_ref().map(|c| c.len()).unwrap_or(0);
                format!("breathe [{} cols{}]", count, oklch_tag)
            } else if anim_type == "sequence" || anim_type == "keyframes" {
                let count = kfs.as_ref().map(|k| k.len()).unwrap_or(0);
                let curve_s = curve.as_deref().unwrap_or("cubic");
                format!("sequence [{} steps: {}{}]", count, curve_s, oklch_tag)
            } else {
                anim_type.clone()
            };

            // Swatches preview if colors are present
            let swatches = if let Some(ref c_list) = cols {
                let mut s_buf = String::new();
                for hex in c_list.iter().take(8) {
                    if let Ok(c) = Color::from_hex(hex) {
                        s_buf.push_str(&c.to_ansi_block());
                    }
                }
                if c_list.len() > 8 {
                    s_buf.push_str("…");
                }
                s_buf
            } else if let Some(ref k_list) = kfs {
                let mut s_buf = String::new();
                for kf in k_list.iter().take(4) {
                    if let Some(first_hex) = kf.zones.first() {
                        if let Ok(c) = Color::from_hex(first_hex) {
                            s_buf.push_str(&c.to_ansi_block());
                        }
                    }
                }
                s_buf
            } else {
                String::new()
            };

            out.push_str(&format!(
                "  \x1b[1m{:<18}\x1b[0m \x1b[33m{:<24}\x1b[0m {}\n",
                name, type_str, swatches
            ));
        }
    }

    out.push_str("\n\x1b[2mUsage: hyperx-rgb <preset>  |  hyperx-rgb animate <preset>\x1b[0m\n");

    print_catalog_paginated(&out);
}

fn print_catalog_paginated(content: &str) {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let is_tty = unsafe { libc::isatty(libc::STDOUT_FILENO) == 1 };
    if is_tty {
        if let Ok(mut child) = Command::new("less")
            .arg("-R")
            .arg("-F")
            .arg("-X")
            .stdin(Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(content.as_bytes());
            }
            let _ = child.wait();
            return;
        }
    }
    print!("{}", content);
}

fn apply_static_colors(colors: [String; 4], name: &str) {
    let mut st = load_state();
    st.mode = "static".to_string();
    st.preset = name.to_string();
    st.colors = colors.clone();
    let _ = save_state(&st);
    let _ = save_current_static();

    // If daemon is running, notify it immediately via Unix domain socket to cross-fade (< 0.05ms)
    let ipc_res = send_daemon_msg(&DaemonMsg::SetStatic {
        colors: colors.clone(),
        preset: name.to_string(),
    });

    if ipc_res.is_err() {
        // Daemon not running: directly write to hardware
        let _ = set_4zones(&colors[0], &colors[1], &colors[2], &colors[3]);
    }

    println!("✓ Applied static preset '{}'", name);
    print_status();
}

fn apply_animated_preset(name: &str) {
    let mut st = load_state();
    st.mode = "animated".to_string();
    st.preset = name.to_string();
    let _ = save_state(&st);

    // Send IPC message if daemon is running, otherwise spawn daemon
    let ipc_res = send_daemon_msg(&DaemonMsg::SetAnimated {
        preset: name.to_string(),
    });

    if ipc_res.is_err() {
        // Daemon not running yet: write initial frame0 and spawn daemon
        let frame0 = anim::get_anim_frame(name, 0.0);
        let _ = set_4zones(&frame0[0], &frame0[1], &frame0[2], &frame0[3]);
        start_daemon_if_needed();
    }

    println!("✓ Applied animated preset '{}' in unified daemon", name);
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 || args[1] == "-h" || args[1] == "--help" || args[1] == "help" {
        print_help();
        return;
    }

    let cmd = args[1].to_lowercase();

    if cmd == "status" {
        print_status();
        return;
    }

    if cmd == "restore" {
        let st = load_state();
        let is_root = unsafe { libc::geteuid() == 0 };
        let is_system_boot = is_root && env::var("SUDO_USER").is_err();

        if st.mode == "animated" {
            // Apply initial frame (< 1ms) so hardware firmware rainbow is overridden immediately
            let frame0 = anim::get_anim_frame(&st.preset, 0.0);
            let _ = set_4zones(&frame0[0], &frame0[1], &frame0[2], &frame0[3]);

            if !is_system_boot {
                apply_animated_preset(&st.preset);
            }
        } else {
            let _ = set_4zones(&st.colors[0], &st.colors[1], &st.colors[2], &st.colors[3]);
            if !is_system_boot && st.power_enabled {
                let ipc_res = send_daemon_msg(&DaemonMsg::SetStatic {
                    colors: st.colors.clone(),
                    preset: st.preset.clone(),
                });
                if ipc_res.is_err() {
                    start_daemon_if_needed();
                }
            }
        }
        return;
    }

    if cmd == "cava" {
        let sub = args.get(2).map(|s| s.to_lowercase()).unwrap_or_else(|| "toggle".to_string());
        let mut st = load_state();

        if sub == "stop" || sub == "off" || sub == "kill" || (sub == "toggle" && st.cava_enabled) {
            st.cava_enabled = false;
            let _ = save_state(&st);
            let _ = send_daemon_msg(&DaemonMsg::SetCava { enabled: false });
            // Apply unmodulated active base colors
            let _ = set_4zones(&st.colors[0], &st.colors[1], &st.colors[2], &st.colors[3]);
            println!("✓ CAVA Audio Reactivity disabled. Steady lighting active.");
        } else {
            st.cava_enabled = true;
            let _ = save_state(&st);
            if send_daemon_msg(&DaemonMsg::SetCava { enabled: true }).is_err() {
                start_daemon_if_needed();
            }
            println!("✓ Zero-Lag CAVA Audio Reactivity ENABLED over '{}'!", st.preset);
            println!("  Music will dynamically pulse the active keys in real-time beat sync.");
        }
        print_status();
        return;
    }

    if cmd == "monitor" {
        let sub = args.get(2).map(|s| s.to_lowercase()).unwrap_or_else(|| "toggle".to_string());
        let mut st = load_state();

        if sub == "stop" || sub == "off" || sub == "kill" || (sub == "toggle" && st.power_enabled) {
            st.power_enabled = false;
            let _ = save_state(&st);
            let _ = send_daemon_msg(&DaemonMsg::SetPower { enabled: false });
            println!("✓ Power & Battery monitoring disabled.");
        } else {
            st.power_enabled = true;
            let _ = save_state(&st);
            if send_daemon_msg(&DaemonMsg::SetPower { enabled: true }).is_err() {
                start_daemon_if_needed();
            }
            println!("✓ Power & Battery monitoring ENABLED in unified daemon.");
        }
        print_status();
        return;
    }

    if cmd == "stop" {
        let _ = send_daemon_msg(&DaemonMsg::Stop);
        stop_animation();
        let mut st = load_state();
        st.mode = "static".to_string();
        st.cava_enabled = false;
        let _ = save_state(&st);
        let _ = set_4zones(&st.colors[0], &st.colors[1], &st.colors[2], &st.colors[3]);
        println!("✓ Daemon stopped. Restored steady lighting.");
        print_status();
        return;
    }

    if cmd == "list" || cmd == "ls" || cmd == "presets" {
        print_presets_catalog();
        return;
    }

    if cmd == "gen" || cmd == "generate" {
        if args.len() < 4 {
            eprintln!("Usage: hyperx-rgb gen <analog|comp|triad|split> <seed_hex>");
            eprintln!("  Example: hyperx-rgb gen triad 7B1FA2");
            process::exit(1);
        }

        let mode_str = &args[2];
        let mode = match HarmonyMode::from_str(mode_str) {
            Some(m) => m,
            None => {
                eprintln!("Error: Unknown harmony mode '{}'. Available: analog, comp, triad, split", mode_str);
                process::exit(1);
            }
        };

        let seed_col = match Color::from_hex(&args[3]) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("Error parsing seed hex '{}': {}", args[3], e);
                process::exit(1);
            }
        };

        let generated = PaletteHarmonizer::generate(mode, &seed_col);
        let hex_colors = [
            generated[0].to_hex(),
            generated[1].to_hex(),
            generated[2].to_hex(),
            generated[3].to_hex(),
        ];

        // Apply ephemerally live to hardware/daemon with smooth cross-fade without overwriting presets.json
        apply_static_colors(hex_colors, "algorithmic-preview");
        println!("✦ Algorithmic Harmony Generated ({} mode from #{}):", mode_str, seed_col.to_hex());
        println!("  To save this palette permanently, run: hyperx-rgb save <custom_name>");
        return;
    }

    if cmd == "save" {
        if args.len() < 3 {
            eprintln!("Error: Missing preset name to save.");
            process::exit(1);
        }
        let name = &args[2];
        if let Err(e) = save_user_preset(name) {
            eprintln!("Error saving preset: {}", e);
            process::exit(1);
        }
        println!("✓ Saved current keyboard colors as user preset '{}'", name);
        return;
    }

    if cmd == "preset" || cmd == "profile" {
        if args.len() < 3 {
            eprintln!("Error: Missing preset name.");
            process::exit(1);
        }
        let name = args[2].to_lowercase();
        if ANIM_PRESETS.contains(&name.as_str()) {
            apply_animated_preset(&name);
        } else {
            let statics = get_all_static_presets();
            if let Some(arr) = statics.get(&name) {
                apply_static_colors(arr.clone(), &name);
            } else {
                eprintln!("Error: Unknown preset '{}'.", name);
                process::exit(1);
            }
        }
        return;
    }

    if cmd == "animate" || cmd == "anim" {
        if args.len() < 3 {
            eprintln!("Usage: hyperx-rgb animate <preset>");
            process::exit(1);
        }
        let sub = args[2].to_lowercase();
        if sub == "stop" {
            let mut st = load_state();
            st.mode = "static".to_string();
            let _ = save_state(&st);
            let _ = set_4zones(&st.colors[0], &st.colors[1], &st.colors[2], &st.colors[3]);
            println!("✓ Animation stopped. Restored steady static lighting.");
            print_status();
            return;
        }

        if ANIM_PRESETS.contains(&sub.as_str()) {
            apply_animated_preset(&sub);
            return;
        }

        let user_all = config::load_all_user_presets();
        if let Some(config::UserPresetValue::Animated { .. }) = user_all.get(&sub) {
            apply_animated_preset(&sub);
            return;
        }

        let mut all_anims: Vec<_> = ANIM_PRESETS.iter().map(|s| s.to_string()).collect();
        for (k, v) in user_all {
            if let config::UserPresetValue::Animated { .. } = v {
                all_anims.push(k);
            }
        }
        all_anims.sort();
        eprintln!("Error: Unknown animation '{}'. Available: {}", sub, all_anims.join(", "));
        process::exit(1);
    }

    if matches!(cmd.as_str(), "wasd" | "left" | "center" | "right" | "all") {
        if args.len() < 3 {
            eprintln!("Error: Missing color hex code for '{}'", cmd);
            process::exit(1);
        }
        match Color::from_hex(&args[2]) {
            Ok(c) => {
                let _ = write_node(&cmd, &c.to_hex());
                let zones = read_all_zones().unwrap_or_default();
                let clean_zones = [
                    zones[0].trim_start_matches('#').to_string(),
                    zones[1].trim_start_matches('#').to_string(),
                    zones[2].trim_start_matches('#').to_string(),
                    zones[3].trim_start_matches('#').to_string(),
                ];
                apply_static_colors(clean_zones, "custom");
            }
            Err(e) => {
                eprintln!("Error: {}", e);
                process::exit(1);
            }
        }
        return;
    }

    // Direct 4-color input: omen-rgb E0B3FF B36BFF 6A2CFF 2B0F6B
    if args.len() == 5 {
        if let (Ok(c0), Ok(c1), Ok(c2), Ok(c3)) = (
            Color::from_hex(&args[1]),
            Color::from_hex(&args[2]),
            Color::from_hex(&args[3]),
            Color::from_hex(&args[4]),
        ) {
            let colors = [c0.to_hex(), c1.to_hex(), c2.to_hex(), c3.to_hex()];
            apply_static_colors(colors, "custom");
            return;
        }
    }

    // Direct single hex: omen-rgb 00FFFF
    if let Ok(c) = Color::from_hex(&args[1]) {
        let colors = [c.to_hex(), c.to_hex(), c.to_hex(), c.to_hex()];
        apply_static_colors(colors, "custom");
        return;
    }

    // Direct animated preset shortcut: omen-rgb violet-wave
    if ANIM_PRESETS.contains(&cmd.as_str()) {
        apply_animated_preset(&cmd);
        return;
    }

    // Direct check in user presets (handles both static and animated)
    let user_all = config::load_all_user_presets();
    if let Some(val) = user_all.get(&cmd) {
        match val {
            config::UserPresetValue::Animated { .. } => {
                apply_animated_preset(&cmd);
                return;
            }
            config::UserPresetValue::Array(arr) if arr.len() == 4 => {
                apply_static_colors([arr[0].clone(), arr[1].clone(), arr[2].clone(), arr[3].clone()], &cmd);
                return;
            }
            config::UserPresetValue::Solid(hex) => {
                apply_static_colors([hex.clone(), hex.clone(), hex.clone(), hex.clone()], &cmd);
                return;
            }
            _ => {}
        }
    }

    // Direct static preset shortcut: omen-rgb midnight-violet
    let statics = get_all_static_presets();
    if let Some(arr) = statics.get(&cmd) {
        apply_static_colors(arr.clone(), &cmd);
        return;
    }

    eprintln!("Error: Unknown command or preset '{}'. Run 'hyperx-rgb --help' for usage.", args[1]);
    process::exit(1);
}
