use std::fs;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use crate::color::Color;
use crate::config::{pid_file, restore_last_static, save_current_static, stop_animation};
use crate::hw::{set_4zones, write_node};

pub const ANIM_PRESETS: &[&str] = &[
    "breathe-violet",
    "breathe-fuchsia",
    "violet-wave",
    "cyber-wave",
    "matrix-rain",
    "fire-pulse",
    "aurora",
    "rainbow-wave",
];

pub fn run_named_anim(name: &str, running: Arc<AtomicBool>) -> io::Result<()> {
    match name {
        "breathe-violet" => {
            let c1 = Color::from_hex("6A2CFF").unwrap();
            let c2 = Color::from_hex("0D0B1F").unwrap();
            anim_breathe(c1, c2, 0.06, running)
        }
        "breathe-fuchsia" => {
            let c1 = Color::from_hex("DB1FFF").unwrap();
            let c2 = Color::from_hex("7030EF").unwrap();
            anim_breathe(c1, c2, 0.06, running)
        }
        "violet-wave" => {
            let palette = vec![
                Color::from_hex("E0B3FF").unwrap(),
                Color::from_hex("B36BFF").unwrap(),
                Color::from_hex("6A2CFF").unwrap(),
                Color::from_hex("2B0F6B").unwrap(),
            ];
            anim_wave_palette(&palette, 0.08, running)
        }
        "cyber-wave" => {
            let c1 = Color::from_hex("00FFFF").unwrap();
            let c2 = Color::from_hex("FF007F").unwrap();
            anim_wave(c1, c2, 0.09, running)
        }
        "matrix-rain" => {
            let c1 = Color::from_hex("00FF33").unwrap();
            let c2 = Color::from_hex("002200").unwrap();
            anim_wave(c1, c2, 0.10, running)
        }
        "fire-pulse" => {
            let palette = vec![
                Color::from_hex("FFF0A0").unwrap(),
                Color::from_hex("FFCC00").unwrap(),
                Color::from_hex("FF5500").unwrap(),
                Color::from_hex("CC0000").unwrap(),
            ];
            anim_wave_palette(&palette, 0.08, running)
        }
        "aurora" => {
            let palette = vec![
                Color::from_hex("50FA7B").unwrap(),
                Color::from_hex("8BE9FD").unwrap(),
                Color::from_hex("BD93F9").unwrap(),
                Color::from_hex("6A2CFF").unwrap(),
            ];
            anim_wave_palette(&palette, 0.06, running)
        }
        "rainbow-wave" => anim_rainbow(0.05, running),
        _ => Err(io::Error::new(io::ErrorKind::InvalidInput, format!("Unknown animation: {}", name))),
    }
}

pub fn anim_breathe(c1: Color, c2: Color, speed: f64, running: Arc<AtomicBool>) -> io::Result<()> {
    let mut t: f64 = 0.0;
    while running.load(Ordering::SeqCst) {
        let factor = (t.sin() + 1.0) / 2.0;
        let c = Color::lerp(c2, c1, factor);
        let _ = write_node("all", &c.to_hex());
        t += speed;
        thread::sleep(Duration::from_millis(30));
    }
    Ok(())
}

pub fn anim_wave(c1: Color, c2: Color, speed: f64, running: Arc<AtomicBool>) -> io::Result<()> {
    let mut t: f64 = 0.0;
    while running.load(Ordering::SeqCst) {
        let f0 = (t.sin() + 1.0) / 2.0;
        let f1 = ((t - 0.8).sin() + 1.0) / 2.0;
        let f2 = ((t - 1.6).sin() + 1.0) / 2.0;
        let f3 = ((t - 2.4).sin() + 1.0) / 2.0;

        let z0 = Color::lerp(c2, c1, f0).to_hex();
        let z1 = Color::lerp(c2, c1, f1).to_hex();
        let z2 = Color::lerp(c2, c1, f2).to_hex();
        let z3 = Color::lerp(c2, c1, f3).to_hex();

        let _ = set_4zones(&z0, &z1, &z2, &z3);
        t += speed;
        thread::sleep(Duration::from_millis(30));
    }
    Ok(())
}

pub fn anim_wave_palette(palette: &[Color], speed: f64, running: Arc<AtomicBool>) -> io::Result<()> {
    let n = palette.len() as f64;
    let mut t: f64 = 0.0;
    while running.load(Ordering::SeqCst) {
        let mut hexes = Vec::with_capacity(4);
        for z_idx in 0..4 {
            let pos = (t + z_idx as f64).rem_euclid(n);
            let i0 = pos.floor() as usize % palette.len();
            let i1 = (i0 + 1) % palette.len();
            let frac = pos - pos.floor();
            let c = Color::lerp(palette[i0], palette[i1], frac);
            hexes.push(c.to_hex());
        }
        let _ = set_4zones(&hexes[0], &hexes[1], &hexes[2], &hexes[3]);
        t += speed;
        thread::sleep(Duration::from_millis(35));
    }
    Ok(())
}

pub fn anim_rainbow(speed: f64, running: Arc<AtomicBool>) -> io::Result<()> {
    let mut t: f64 = 0.0;
    while running.load(Ordering::SeqCst) {
        let h0 = (t * 60.0).rem_euclid(360.0);
        let h1 = ((t - 0.7) * 60.0).rem_euclid(360.0);
        let h2 = ((t - 1.4) * 60.0).rem_euclid(360.0);
        let h3 = ((t - 2.1) * 60.0).rem_euclid(360.0);

        let z0 = Color::hsv_to_rgb(h0, 1.0, 1.0).to_hex();
        let z1 = Color::hsv_to_rgb(h1, 1.0, 1.0).to_hex();
        let z2 = Color::hsv_to_rgb(h2, 1.0, 1.0).to_hex();
        let z3 = Color::hsv_to_rgb(h3, 1.0, 1.0).to_hex();

        let _ = set_4zones(&z0, &z1, &z2, &z3);
        t += speed;
        thread::sleep(Duration::from_millis(30));
    }
    Ok(())
}

pub fn start_daemon<F>(desc: &str, run_fn: F) -> io::Result<()>
where
    F: FnOnce(Arc<AtomicBool>) + Send + 'static,
{
    stop_animation();
    save_current_static()?;

    unsafe {
        let pid = libc::fork();
        if pid < 0 {
            return Err(io::Error::last_os_error());
        }
        if pid == 0 {
            // Child process
            libc::setsid();

            // Write PID
            let my_pid = std::process::id();
            let _ = fs::write(pid_file(), format!("{}\n", my_pid));

            // Redirect stdin/stdout/stderr to /dev/null
            if let Ok(devnull) = fs::OpenOptions::new().read(true).write(true).open("/dev/null") {
                use std::os::unix::io::AsRawFd;
                let fd = devnull.as_raw_fd();
                libc::dup2(fd, 0);
                libc::dup2(fd, 1);
                libc::dup2(fd, 2);
            }

            let running = Arc::new(AtomicBool::new(true));
            let r_clone = running.clone();

            // Set up signal handling
            extern "C" fn sig_handler(_: libc::c_int) {
                restore_last_static();
                let _ = fs::remove_file(pid_file());
                std::process::exit(0);
            }

            libc::signal(libc::SIGTERM, sig_handler as usize);
            libc::signal(libc::SIGINT, sig_handler as usize);

            run_fn(r_clone);

            restore_last_static();
            let _ = fs::remove_file(pid_file());
            std::process::exit(0);
        } else {
            // Parent process
            println!("✓ Started sustaining '{}' in background (PID {})", desc, pid);
            println!("  Run 'omen-rgb animate stop' or choose any static preset to stop.");
            Ok(())
        }
    }
}
