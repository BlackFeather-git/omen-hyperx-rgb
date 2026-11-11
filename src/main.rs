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
mod sddm;
mod state;

use std::env;
use std::io::{self, Write};
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use anim::ANIM_PRESETS;
use color::Color;
use config::{is_anim_running, save_user_preset, stop_animation};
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

    println!("\x1b[1;36m=== HP OMEN / HyperX 4-Zone RGB Keyboard (Rust v4.2) ===\x1b[0m");
    println!("  \x1b[1mUnified Daemon:     \x1b[0m {}", daemon_str);
    println!("  \x1b[1mActive Preset/Mode: \x1b[0m {} ({})", st.preset, st.mode);
    println!("  \x1b[1mCAVA Audio Sync:    \x1b[0m {}", cava_str);
    println!("  \x1b[1mPower Monitor:      \x1b[0m {}", power_str);
    println!("  \x1b[1mHardware Power:     \x1b[0m {} - {}%", ac, bat);
    println!("  \x1b[1mEC Bus Telemetry:   \x1b[0m {}", telemetry_str);
    println!("  \x1b[1mHardware Backlight: \x1b[0m Fn + F9 physical toggle (50% ⇄ 100% | 'hyperx-rgb off' for black)");
    println!("  \x1b[1mZone 0 (WASD):      \x1b[0m {} {}", c0.to_ansi_block(), c0);
    println!("  \x1b[1mZone 1 (Left):      \x1b[0m {} {}", c1.to_ansi_block(), c1);
    println!("  \x1b[1mZone 2 (Center):    \x1b[0m {} {}", c2.to_ansi_block(), c2);
    println!("  \x1b[1mZone 3 (Right):     \x1b[0m {} {}", c3.to_ansi_block(), c3);
}

static STUDIO_RUNNING: AtomicBool = AtomicBool::new(true);

extern "C" fn handle_studio_sigint(_: libc::c_int) {
    STUDIO_RUNNING.store(false, Ordering::SeqCst);
}

fn get_terminal_width() -> usize {
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) == 0 && ws.ws_col > 0 {
            ws.ws_col as usize
        } else {
            80
        }
    }
}

#[inline]
fn char_width(c: char) -> usize {
    let cp = c as u32;
    if cp < 0x20 || (0x7F..=0x9F).contains(&cp) {
        0
    } else if (0x1100..=0x115F).contains(&cp)
        || cp == 0x2329
        || cp == 0x232A
        || cp == 0x26A1 // ⚡ High Voltage
        || cp == 0x26A0 // ⚠️ Warning
        || (0x2E80..=0xA4CF).contains(&cp)
        || (0xAC00..=0xD7A3).contains(&cp)
        || (0xF900..=0xFAFF).contains(&cp)
        || (0xFE10..=0xFE19).contains(&cp)
        || (0xFE30..=0xFE6F).contains(&cp)
        || (0xFF00..=0xFF60).contains(&cp)
        || (0xFFE0..=0xFFE6).contains(&cp)
        || (0x1F000..=0x1FAFF).contains(&cp) // Emojis (🔋, etc.)
    {
        2
    } else {
        1
    }
}

fn visible_len(s: &str) -> usize {
    let mut in_escape = false;
    let mut len = 0;
    for c in s.chars() {
        if c == '\x1b' {
            in_escape = true;
        } else if in_escape {
            if c.is_ascii_alphabetic() {
                in_escape = false;
            }
        } else {
            len += char_width(c);
        }
    }
    len
}

fn center_text(s: &str, width: usize) -> String {
    let vlen = visible_len(s);
    if vlen >= width {
        return s.to_string();
    }
    let total_pad = width - vlen;
    let left_pad = total_pad / 2;
    let right_pad = total_pad - left_pad;
    format!("{}{}{}", " ".repeat(left_pad), s, " ".repeat(right_pad))
}

fn make_box_line(left: &str, fill: char, right: &str, inner_w: usize) -> String {
    format!("{}{}{}\n", left, fill.to_string().repeat(inner_w + 2), right)
}

fn make_box_row(content: &str, inner_w: usize) -> String {
    let vlen = visible_len(content);
    let pad = inner_w.saturating_sub(vlen);
    format!("│ {}{} │\n", content, " ".repeat(pad))
}

fn make_two_col(
    left_label: &str,
    left_val: &str,
    right_label: &str,
    right_val: &str,
    inner_w: usize,
) -> String {
    let left_w = (inner_w * 48) / 100;
    let right_w = inner_w - left_w;

    let left_vlen = visible_len(left_label) + visible_len(left_val);
    let left_pad = left_w.saturating_sub(left_vlen);
    let left_part = format!("{}{}{}", left_label, left_val, " ".repeat(left_pad));

    let right_vlen = visible_len(right_label) + visible_len(right_val);
    let right_pad = right_w.saturating_sub(right_vlen);
    let right_part = format!("{}{}{}", right_label, right_val, " ".repeat(right_pad));

    let total = format!("{}{}", left_part, right_part);
    make_box_row(&total, inner_w)
}

fn run_studio(once: bool) {
    use std::io::IsTerminal;
    let is_term = std::io::stdout().is_terminal();

    if !once && is_term {
        unsafe {
            libc::signal(libc::SIGINT, handle_studio_sigint as *const () as libc::sighandler_t);
            libc::signal(libc::SIGTERM, handle_studio_sigint as *const () as libc::sighandler_t);
        }
        // Hide terminal cursor and clear screen
        print!("\x1b[?25l\x1b[2J");
        let _ = io::stdout().flush();
    }

    let mut tick_counter: usize = 0;
    let mut last_term_w = 0;
    let mut cached_daemon_status = String::new();
    let mut cached_telemetry_str = String::new();
    let mut cached_power_str = String::new();
    let mut cached_preset_str = String::new();
    let mut cached_cava_str = String::new();

    while STUDIO_RUNNING.load(Ordering::SeqCst) {
        // Query slower IPC and system power state every 15 ticks (~240ms at 60 Hz)
        if tick_counter % 15 == 0 {
            let st = load_state();
            let pid = is_anim_running();
            cached_daemon_status = if let Some(p) = pid {
                format!("\x1b[1;32mOnline (PID {})\x1b[0m", p)
            } else {
                "\x1b[1;30mOffline (Static)\x1b[0m".to_string()
            };

            let ac = if power::is_ac_online() { "AC (⚡)" } else { "Battery (🔋)" };
            let bat = power::get_battery_capacity();
            cached_power_str = format!("{} - {}%", ac, bat);

            let raw_telemetry = if pid.is_some() {
                if let Ok(reply) = send_daemon_msg(&DaemonMsg::GetTelemetry) {
                    reply.msg
                } else {
                    "Active".to_string()
                }
            } else {
                "0 w/s (0.0% EC duty)".to_string()
            };
            let short_telemetry = raw_telemetry
                .replace("writes/sec", "w/s")
                .replace("EC duty cycle", "EC duty");
            cached_telemetry_str = format!("\x1b[1;33m{}\x1b[0m", short_telemetry);

            cached_cava_str = if st.cava_enabled {
                "\x1b[1;32mActive (Stereo 2.1)\x1b[0m".to_string()
            } else {
                "\x1b[1;30mDisabled\x1b[0m".to_string()
            };

            let mode_tag = if st.mode == "animated" { "anim" } else { "static" };
            cached_preset_str = format!("{} ({})", st.preset, mode_tag);
        }
        tick_counter = tick_counter.wrapping_add(1);

        // Always read live hardware zones at silky 60 Hz
        let zones = read_all_zones().unwrap_or_else(|_| [
            "000000".to_string(),
            "000000".to_string(),
            "000000".to_string(),
            "000000".to_string(),
        ]);

        let c0 = Color::from_hex(&zones[0]).unwrap_or(Color::BLACK);
        let c1 = Color::from_hex(&zones[1]).unwrap_or(Color::BLACK);
        let c2 = Color::from_hex(&zones[2]).unwrap_or(Color::BLACK);
        let c3 = Color::from_hex(&zones[3]).unwrap_or(Color::BLACK);

        let (l0, _, _) = c0.to_oklch();
        let (l1, _, _) = c1.to_oklch();
        let (l2, _, _) = c2.to_oklch();
        let (l3, _, _) = c3.to_oklch();

        // Dynamic responsive geometry adapting to terminal resize
        let term_w = get_terminal_width();
        if term_w != last_term_w && !once && is_term {
            print!("\x1b[2J"); // Clear artifacts when terminal dimensions shift
            last_term_w = term_w;
        }

        let box_w = term_w.clamp(68, 120);
        let inner_w = box_w.saturating_sub(4);

        let gap = 2;
        let total_gaps = 3 * gap;
        let zone_w = (inner_w.saturating_sub(total_gaps)) / 4;
        let actual_grid_w = zone_w * 4 + total_gaps;
        let grid_pad_left = (inner_w.saturating_sub(actual_grid_w)) / 2;
        let grid_indent = " ".repeat(grid_pad_left);

        let mut out = String::with_capacity(4096);
        if !once && is_term {
            out.push_str("\x1b[H"); // Cursor home (flicker-free redraw)
        }

        // Top Border
        out.push_str(&make_box_line("\x1b[1;36m┌", '─', "┐\x1b[0m", inner_w));

        // Header Title
        let title = "\x1b[1;37mHP OMEN / HYPERX RGB STUDIO COCKPIT v4.2 (Rust 60Hz)\x1b[0m";
        out.push_str(&make_box_row(&center_text(title, inner_w), inner_w));

        // Separator
        out.push_str(&make_box_line("\x1b[1;36m├", '─', "┤\x1b[0m", inner_w));

        // Metadata rows (Two-column layout, borders mathematically locked)
        out.push_str(&make_two_col(
            "\x1b[1mDaemon: \x1b[0m",
            &cached_daemon_status,
            "\x1b[1mEC Bus: \x1b[0m",
            &cached_telemetry_str,
            inner_w,
        ));
        out.push_str(&make_two_col(
            "\x1b[1mPreset: \x1b[0m",
            &cached_preset_str,
            "\x1b[1mPower:  \x1b[0m",
            &cached_power_str,
            inner_w,
        ));
        out.push_str(&make_two_col(
            "\x1b[1mAudio:  \x1b[0m",
            &cached_cava_str,
            "\x1b[1mDecay:  \x1b[0m",
            "120ms (Analog)",
            inner_w,
        ));

        // Separator before Zone Visualizer
        out.push_str(&make_box_line("\x1b[1;36m├", '─', "┤\x1b[0m", inner_w));

        // Zone Headers
        let header_row = format!(
            "{}\x1b[1;33m{}\x1b[0m{}\x1b[1;33m{}\x1b[0m{}\x1b[1;33m{}\x1b[0m{}\x1b[1;33m{}\x1b[0m",
            grid_indent,
            center_text("[ ZONE 0: WASD ]", zone_w),
            " ".repeat(gap),
            center_text("[ ZONE 1: LEFT ]", zone_w),
            " ".repeat(gap),
            center_text("[ ZONE 2: CENTER ]", zone_w),
            " ".repeat(gap),
            center_text("[ ZONE 3: RIGHT ]", zone_w),
        );
        out.push_str(&make_box_row(&header_row, inner_w));

        // Zone Swatches (2 rows of rich TrueColor blocks)
        let swatch_row = format!(
            "{}{}{}{}{}{}{}{}",
            grid_indent,
            c0.to_ansi_wide_bar(zone_w),
            " ".repeat(gap),
            c1.to_ansi_wide_bar(zone_w),
            " ".repeat(gap),
            c2.to_ansi_wide_bar(zone_w),
            " ".repeat(gap),
            c3.to_ansi_wide_bar(zone_w),
        );
        out.push_str(&make_box_row(&swatch_row, inner_w));
        out.push_str(&make_box_row(&swatch_row, inner_w));

        // Zone Hex Codes
        let hex_row = format!(
            "{}{}{}{}{}{}{}{}",
            grid_indent,
            center_text(&format!("#{}", c0.to_hex()), zone_w),
            " ".repeat(gap),
            center_text(&format!("#{}", c1.to_hex()), zone_w),
            " ".repeat(gap),
            center_text(&format!("#{}", c2.to_hex()), zone_w),
            " ".repeat(gap),
            center_text(&format!("#{}", c3.to_hex()), zone_w),
        );
        out.push_str(&make_box_row(&hex_row, inner_w));

        // Zone Perceptual Lightness
        let lch_row = format!(
            "{}{}{}{}{}{}{}{}",
            grid_indent,
            center_text(&format!("L: {:.2}", l0), zone_w),
            " ".repeat(gap),
            center_text(&format!("L: {:.2}", l1), zone_w),
            " ".repeat(gap),
            center_text(&format!("L: {:.2}", l2), zone_w),
            " ".repeat(gap),
            center_text(&format!("L: {:.2}", l3), zone_w),
        );
        out.push_str(&make_box_row(&lch_row, inner_w));

        // Bottom Border
        out.push_str(&make_box_line("\x1b[1;36m└", '─', "┘\x1b[0m", inner_w));

        if !once && is_term {
            out.push_str("\x1b[2m  Live rendering at 60 Hz. Press Ctrl+C to exit.\x1b[0m\x1b[K\n");
        }

        print!("{}", out);
        let _ = io::stdout().flush();

        if once || !is_term {
            break;
        }

        // 60 Hz visual telemetry loop (16.6ms)
        thread::sleep(Duration::from_millis(16));
    }

    if is_term {
        print!("\x1b[?25h\n"); // Restore cursor
        let _ = io::stdout().flush();
    }
}

#[cfg(test)]
mod monitor_tests {
    use super::*;

    #[test]
    fn test_visible_len_checks() {
        assert_eq!(visible_len("Hello"), 5);
        assert_eq!(visible_len("\x1b[1mPower:  \x1b[0m"), 8);
        assert_eq!(visible_len("AC (⚡) - 80%"), 13);
    }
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
        r#"hyperx-rgb 4.2 (Rust) - Unified Dynamic 4-Zone RGB Controller

Usage:
  hyperx-rgb status                   Show live RGB status, CAVA sync, & battery telemetry
  hyperx-rgb studio                   Open real-time interactive TrueColor RGB Cockpit
  hyperx-rgb list                     Browse all presets in an interactive scrollable color catalog
  hyperx-rgb sddm                     Synchronize lighting to active SDDM display manager theme
  hyperx-rgb boot                     Alias for SDDM theme synchronization during system boot
  hyperx-rgb restore                  Restore active desktop state (or SDDM theme during early boot)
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
  hyperx-rgb cava                     Toggle Zero-Lag CAVA Stereo Audio Reactivity (pulses active preset)
  hyperx-rgb cava stop                Turn off audio reactivity (returns to steady preset)
  hyperx-rgb power [on|off]           Toggle AC Lightning & Battery Guard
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
    let _ = crate::config::save_static_state(&colors);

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
        // Daemon not running yet: start daemon directly.
        // The daemon reads active hardware colors and executes a smooth liquid OKLCH cross-fade.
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

    if cmd == "lock" {
        let is_root = unsafe { libc::geteuid() == 0 };
        if is_root {
            let _ = sddm::apply_sddm_theme();
        } else {
            let _ = send_daemon_msg(&DaemonMsg::SetLocked { locked: true });
        }
        return;
    }

    if cmd == "unlock" {
        let is_root = unsafe { libc::geteuid() == 0 };
        if is_root {
            let st = load_state();
            let _ = set_4zones(&st.colors[0], &st.colors[1], &st.colors[2], &st.colors[3]);
        } else {
            let _ = send_daemon_msg(&DaemonMsg::SetLocked { locked: false });
            let _ = send_daemon_msg(&DaemonMsg::ForceRestore);
        }
        return;
    }

    if cmd == "restore" {
        let is_root = unsafe { libc::geteuid() == 0 };
        let is_system_boot = is_root && env::var("SUDO_USER").is_err();

        if is_system_boot {
            // Early boot service: synchronize to active SDDM display manager theme
            let _ = sddm::apply_sddm_theme();
            return;
        }

        let st = load_state();
        if st.mode == "animated" {
            // User session login: smoothly cross-fade into live animation
            apply_animated_preset(&st.preset);
        } else {
            if st.power_enabled {
                let ipc_res = send_daemon_msg(&DaemonMsg::ForceRestore);
                if ipc_res.is_err() {
                    // Daemon will start and smoothly cross-fade from whatever is physically on the keyboard
                    start_daemon_if_needed();
                }
            } else {
                let _ = set_4zones(&st.colors[0], &st.colors[1], &st.colors[2], &st.colors[3]);
            }
        }
        return;
    }

    if cmd == "sddm" || cmd == "boot" {
        match sddm::apply_sddm_theme() {
            Ok(cols) => {
                println!("✓ Synchronized keyboard RGB to active SDDM display theme:");
                println!(
                    "  WASD: #{}, Left: #{}, Center: #{}, Right: #{}",
                    cols[0].to_hex(),
                    cols[1].to_hex(),
                    cols[2].to_hex(),
                    cols[3].to_hex()
                );
            }
            Err(e) => {
                eprintln!("Error synchronizing SDDM theme: {}", e);
                process::exit(1);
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

    if cmd == "studio" || cmd == "cockpit" {
        let once = args.iter().any(|a| a == "--once");
        run_studio(once);
        return;
    }

    if cmd == "power" || (cmd == "monitor" && args.get(2).map(|s| matches!(s.to_lowercase().as_str(), "on" | "off" | "stop" | "kill" | "toggle" | "start")).unwrap_or(false)) {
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

    if cmd == "monitor" {
        let once = args.iter().any(|a| a == "--once");
        run_studio(once);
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
