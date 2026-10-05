mod anim;
mod cava;
mod color;
mod config;
mod hw;
mod power;
mod presets;

use std::env;
use std::process;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use anim::ANIM_PRESETS;
use color::Color;
use config::{is_anim_running, restore_last_static, save_current_static, save_user_preset, stop_animation};
use hw::{is_driver_loaded, read_all_zones, set_4zones, write_node};
use presets::get_all_static_presets;

fn print_status() {
    if !is_driver_loaded() {
        eprintln!("Error: /sys/devices/platform/omen-hyperx-rgb not found.");
        eprintln!("Is the omen_hyperx_rgb kernel module loaded?");
        process::exit(1);
    }

    let pid = is_anim_running();
    let anim_status = if let Some(p) = pid {
        format!("\x1b[1;32mActive (PID {})\x1b[0m", p)
    } else {
        "\x1b[1;30mNone (Static Mode)\x1b[0m".to_string()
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

    println!("\x1b[1;36m=== HP OMEN / HyperX 4-Zone RGB Keyboard (Rust v2.0) ===\x1b[0m");
    println!("  \x1b[1mAnimation / Mode:   \x1b[0m {}", anim_status);
    println!("  \x1b[1mPower Status:       \x1b[0m {} - {}%", ac, bat);
    println!("  \x1b[1mHardware Backlight: \x1b[0m Physical F9 button toggled");
    println!("  \x1b[1mZone 0 (WASD):      \x1b[0m {} {}", c0.to_ansi_block(), c0);
    println!("  \x1b[1mZone 1 (Left):      \x1b[0m {} {}", c1.to_ansi_block(), c1);
    println!("  \x1b[1mZone 2 (Center):    \x1b[0m {} {}", c2.to_ansi_block(), c2);
    println!("  \x1b[1mZone 3 (Right):     \x1b[0m {} {}", c3.to_ansi_block(), c3);
}

fn print_help() {
    let statics = get_all_static_presets();
    let mut s_names: Vec<_> = statics.keys().cloned().collect();
    s_names.sort();
    let s_str = s_names.join(", ");
    let a_str = ANIM_PRESETS.join(", ");

    println!(
        r#"omen-rgb 2.0 (Rust) - Blazing Fast HP OMEN 4-Zone RGB Controller

Usage:
  omen-rgb status                   Show current RGB status, battery & power info
  omen-rgb restore                  Instantly restore last saved static state (< 1ms)
  omen-rgb all <hex>                Set all zones to <hex> color
  omen-rgb wasd <hex>               Set WASD keys (Zone 0)
  omen-rgb left <hex>               Set Left cluster (Zone 1)
  omen-rgb center <hex>             Set Center cluster (Zone 2)
  omen-rgb right <hex>              Set Right / Numpad (Zone 3)
  omen-rgb <z0> <z1> <z2> <z3>      Set all 4 zones directly
  omen-rgb theme <z0> <z1> <z2> <z3> Set 4 zones with LED Vibrancy Boost (Matugen)
  omen-rgb preset <name>            Apply static lighting preset
  omen-rgb save <name>              Save current 4-zone state as custom preset

Animations & Daemons:
  omen-rgb animate <preset>         Run animated preset in background
  omen-rgb animate stop             Stop active animation & restore static colors
  omen-rgb cava                     Real-time CAVA Audio Visualizer mode (All 4 zones)
  omen-rgb cava stop                Stop audio visualizer
  omen-rgb monitor                  Start Power/Battery & Charger Monitor in background
  omen-rgb monitor stop             Stop power monitor

Static Presets:
  {}

Animated Presets:
  {}

Examples:
  omen-rgb midnight-violet
  omen-rgb cava
  omen-rgb monitor
  omen-rgb theme 58A4FF B36BFF 6A2CFF 2B0F6B
"#,
        s_str, a_str
    );
}

fn set_static_preset(name: &str) {
    stop_animation();
    let presets = get_all_static_presets();
    if let Some(arr) = presets.get(name) {
        if let Err(e) = set_4zones(&arr[0], &arr[1], &arr[2], &arr[3]) {
            eprintln!("Error applying preset: {}", e);
            process::exit(1);
        }
        let _ = save_current_static();
        println!("✓ Applied preset '{}'", name);
        print_status();
    } else {
        eprintln!("Error: Unknown preset '{}'.", name);
        process::exit(1);
    }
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
        if restore_last_static() {
            println!("✓ Restored static RGB state.");
        } else {
            // Default to midnight-violet if no previous state
            let _ = set_4zones("E0B3FF", "B36BFF", "6A2CFF", "2B0F6B");
            println!("✓ Restored default midnight-violet RGB state.");
        }
        return;
    }

    if cmd == "theme" {
        if args.len() < 6 {
            eprintln!("Usage: omen-rgb theme <wasd_hex> <left_hex> <center_hex> <right_hex>");
            process::exit(1);
        }
        stop_animation();
        let raw_c = [
            Color::from_hex(&args[2]).unwrap_or(Color::new(255, 255, 255)),
            Color::from_hex(&args[3]).unwrap_or(Color::new(180, 100, 255)),
            Color::from_hex(&args[4]).unwrap_or(Color::new(100, 40, 255)),
            Color::from_hex(&args[5]).unwrap_or(Color::new(40, 15, 100)),
        ];

        // Apply LED Vibrancy Boost: pushes saturation >= 85% & locks lightness to 45%..60%
        let boosted: Vec<Color> = raw_c.iter().map(|c| c.boost_vibrancy()).collect();

        if let Err(e) = set_4zones(
            &boosted[0].to_hex(),
            &boosted[1].to_hex(),
            &boosted[2].to_hex(),
            &boosted[3].to_hex(),
        ) {
            eprintln!("Error applying theme: {}", e);
            process::exit(1);
        }
        let _ = save_current_static();
        println!("✓ Applied Matugen Theme with LED Vibrancy Boost:");
        println!("  WASD:   {} -> {} {}", raw_c[0].to_ansi_block(), boosted[0].to_ansi_block(), boosted[0]);
        println!("  Left:   {} -> {} {}", raw_c[1].to_ansi_block(), boosted[1].to_ansi_block(), boosted[1]);
        println!("  Center: {} -> {} {}", raw_c[2].to_ansi_block(), boosted[2].to_ansi_block(), boosted[2]);
        println!("  Right:  {} -> {} {}", raw_c[3].to_ansi_block(), boosted[3].to_ansi_block(), boosted[3]);
        return;
    }

    if matches!(cmd.as_str(), "wasd" | "left" | "center" | "right" | "all") {
        stop_animation();
        if args.len() < 3 {
            eprintln!("Error: Missing color hex code for '{}'", cmd);
            process::exit(1);
        }
        match Color::from_hex(&args[2]) {
            Ok(c) => {
                if let Err(e) = write_node(&cmd, &c.to_hex()) {
                    eprintln!("Error writing node: {}", e);
                    process::exit(1);
                }
                let _ = save_current_static();
                println!("✓ Set {} to {}", cmd, c);
            }
            Err(e) => {
                eprintln!("Error: {}", e);
                process::exit(1);
            }
        }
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
            let n_clone = name.clone();
            let _ = anim::start_daemon(&name, move |r| {
                let _ = anim::run_named_anim(&n_clone, r);
            });
        } else {
            set_static_preset(&name);
        }
        return;
    }

    if cmd == "cava" {
        if args.len() > 2 && matches!(args[2].as_str(), "stop" | "kill") {
            if stop_animation() {
                println!("✓ CAVA visualizer stopped. Restored previous static color.");
            } else {
                println!("No visualizer or animation was running.");
            }
            print_status();
            return;
        }

        let foreground = args.iter().any(|a| a == "--fg" || a == "-f");
        if foreground {
            println!("Starting CAVA Audio Visualizer in foreground (Press Ctrl+C to stop)...");
            let running = Arc::new(AtomicBool::new(true));
            let r_clone = running.clone();

            ctrlc_handler(running);
            let _ = cava::run_cava_loop(None, r_clone);
            restore_last_static();
            println!("\n✓ Restored previous static color.");
            print_status();
        } else {
            let _ = anim::start_daemon("CAVA Audio Visualizer", |r| {
                let _ = cava::run_cava_loop(None, r);
            });
        }
        return;
    }

    if cmd == "monitor" {
        if args.len() > 2 && matches!(args[2].as_str(), "stop" | "kill") {
            if stop_animation() {
                println!("✓ Power monitor stopped. Restored previous static color.");
            } else {
                println!("No monitor was running.");
            }
            print_status();
            return;
        }

        let foreground = args.iter().any(|a| a == "--fg" || a == "-f");
        if foreground {
            println!("Starting Power & Battery Monitor in foreground (Press Ctrl+C to stop)...");
            let running = Arc::new(AtomicBool::new(true));
            let r_clone = running.clone();

            ctrlc_handler(running);
            let _ = power::run_power_monitor_loop(r_clone);
            restore_last_static();
            println!("\n✓ Restored previous static color.");
            print_status();
        } else {
            let _ = anim::start_daemon("Power & Battery Monitor", |r| {
                let _ = power::run_power_monitor_loop(r);
            });
        }
        return;
    }

    if cmd == "animate" || cmd == "anim" {
        if args.len() < 3 {
            eprintln!("Usage: omen-rgb animate <preset|stop|breathe|wave>");
            process::exit(1);
        }
        let sub = args[2].to_lowercase();
        if sub == "stop" || sub == "kill" {
            if stop_animation() {
                println!("✓ Animation stopped. Restored previous static color.");
            } else {
                println!("No animation was running.");
            }
            print_status();
            return;
        }

        if ANIM_PRESETS.contains(&sub.as_str()) {
            let s_clone = sub.clone();
            let _ = anim::start_daemon(&sub, move |r| {
                let _ = anim::run_named_anim(&s_clone, r);
            });
            return;
        }

        if sub == "breathe" {
            let c1 = args.get(3).and_then(|s| Color::from_hex(s).ok()).unwrap_or(Color::new(106, 44, 255));
            let c2 = args.get(4).and_then(|s| Color::from_hex(s).ok()).unwrap_or(Color::new(13, 11, 31));
            let _ = anim::start_daemon("custom breathe", move |r| {
                let _ = anim::anim_breathe(c1, c2, 0.06, r);
            });
            return;
        }

        if sub == "wave" {
            let c1 = args.get(3).and_then(|s| Color::from_hex(s).ok()).unwrap_or(Color::new(0, 255, 255));
            let c2 = args.get(4).and_then(|s| Color::from_hex(s).ok()).unwrap_or(Color::new(219, 31, 255));
            let _ = anim::start_daemon("custom wave", move |r| {
                let _ = anim::anim_wave(c1, c2, 0.09, r);
            });
            return;
        }

        eprintln!("Error: Unknown animation '{}'.", sub);
        process::exit(1);
    }

    // Direct 4-color input: omen-rgb E0B3FF B36BFF 6A2CFF 2B0F6B
    if args.len() == 5 {
        if let (Ok(c0), Ok(c1), Ok(c2), Ok(c3)) = (
            Color::from_hex(&args[1]),
            Color::from_hex(&args[2]),
            Color::from_hex(&args[3]),
            Color::from_hex(&args[4]),
        ) {
            stop_animation();
            if let Err(e) = set_4zones(&c0.to_hex(), &c1.to_hex(), &c2.to_hex(), &c3.to_hex()) {
                eprintln!("Error writing zones: {}", e);
                process::exit(1);
            }
            let _ = save_current_static();
            println!("✓ Staged 4 zones: {}, {}, {}, {}", c0, c1, c2, c3);
            print_status();
            return;
        }
    }

    // Direct single hex: omen-rgb 00FFFF
    if let Ok(c) = Color::from_hex(&args[1]) {
        stop_animation();
        if let Err(e) = write_node("all", &c.to_hex()) {
            eprintln!("Error writing all zones: {}", e);
            process::exit(1);
        }
        let _ = save_current_static();
        println!("✓ Set all zones to {}", c);
        return;
    }

    // Direct animated preset shortcut: omen-rgb violet-wave
    if ANIM_PRESETS.contains(&cmd.as_str()) {
        let c_clone = cmd.clone();
        let _ = anim::start_daemon(&cmd, move |r| {
            let _ = anim::run_named_anim(&c_clone, r);
        });
        return;
    }

    // Direct static preset shortcut: omen-rgb midnight-violet
    let statics = get_all_static_presets();
    if statics.contains_key(&cmd) {
        set_static_preset(&cmd);
        return;
    }

    eprintln!("Error: Unknown command or preset '{}'. Run 'omen-rgb --help' for usage.", args[1]);
    process::exit(1);
}

fn ctrlc_handler(_running: Arc<AtomicBool>) {
    extern "C" fn handler(_: libc::c_int) {
        restore_last_static();
        process::exit(0);
    }
    unsafe {
        libc::signal(libc::SIGINT, handler as *const () as usize);
        libc::signal(libc::SIGTERM, handler as *const () as usize);
    }
}
