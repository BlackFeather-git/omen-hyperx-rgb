use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

static CACHED_LOCKER_PID: AtomicU32 = AtomicU32::new(0);
static CACHED_LID_PATH: OnceLock<Option<String>> = OnceLock::new();
static CACHED_NOCTALIA_SOCK: Mutex<Option<PathBuf>> = Mutex::new(None);

const KNOWN_LOCKERS: &[&str] = &[
    "hyprlock",
    "swaylock",
    "gtklock",
    "waylock",
    "i3lock",
    "kscreenlocker_greet",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionState {
    pub lid_closed: bool,
    pub locked: bool,
    pub gamemode: bool,
}

pub struct SessionSentinel {
    committed: SessionState,
    pending: SessionState,
    consecutive_matches: u8,
    gamemode_active_flag: Arc<AtomicBool>,
    locked_active_flag: Arc<AtomicBool>,
    explicit_lock: Option<bool>,
    worker_stop_flag: Arc<AtomicBool>,
}

impl SessionSentinel {
    pub fn new() -> Self {
        let gamemode_flag = Arc::new(AtomicBool::new(false));
        let locked_flag = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let gm_clone = Arc::clone(&gamemode_flag);
        let lock_clone = Arc::clone(&locked_flag);
        let stop_clone = Arc::clone(&stop_flag);

        // Dedicated background worker: polls gamemode and Noctalia/logind lock state asynchronously
        thread::spawn(move || {
            let mut tick: usize = 0;
            while !stop_clone.load(Ordering::Relaxed) {
                // Check lock status every 250ms
                let is_locked = Self::check_session_locked_deep();
                lock_clone.store(is_locked, Ordering::Relaxed);

                // Check gamemode every 2 seconds
                if tick % 8 == 0 {
                    let gm = Self::query_gamemode();
                    gm_clone.store(gm, Ordering::Relaxed);
                }
                tick = tick.wrapping_add(1);

                for _ in 0..5 {
                    if stop_clone.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        });

        let initial_locked = Self::check_session_locked_deep();
        locked_flag.store(initial_locked, Ordering::Relaxed);

        let initial = SessionState {
            lid_closed: Self::check_lid_closed(),
            locked: initial_locked,
            gamemode: false,
        };

        Self {
            committed: initial,
            pending: initial,
            consecutive_matches: 2,
            gamemode_active_flag: gamemode_flag,
            locked_active_flag: locked_flag,
            explicit_lock: None,
            worker_stop_flag: stop_flag,
        }
    }

    pub fn set_explicit_lock(&mut self, locked: bool) {
        self.explicit_lock = Some(locked);
        self.locked_active_flag.store(locked, Ordering::Relaxed);
        self.committed.locked = locked;
        self.pending.locked = locked;
        self.consecutive_matches = 2;
    }

    /// Cached O(1) ACPI lid state reader after first discovery
    pub fn check_lid_closed() -> bool {
        let resolved = CACHED_LID_PATH.get_or_init(|| {
            const LID_PATHS: &[&str] = &[
                "/proc/acpi/button/lid/LID0/state",
                "/proc/acpi/button/lid/LID1/state",
                "/proc/acpi/button/lid/LID/state",
            ];
            for &p in LID_PATHS {
                if Path::new(p).exists() {
                    return Some(p.to_string());
                }
            }
            if let Ok(entries) = fs::read_dir("/proc/acpi/button/lid") {
                for entry in entries.flatten() {
                    let state_file = entry.path().join("state");
                    if state_file.exists() {
                        return Some(state_file.to_string_lossy().into_owned());
                    }
                }
            }
            None
        });

        if let Some(ref path) = resolved {
            if let Ok(content) = fs::read_to_string(path) {
                return content.contains("closed");
            }
        }
        false
    }

    #[inline]
    fn is_locker_comm(comm: &str) -> bool {
        let trimmed = comm.trim();
        KNOWN_LOCKERS.contains(&trimmed)
    }

    /// Check if Noctalia Wayland shell is currently showing its lock surface
    fn check_noctalia_locked() -> Option<bool> {
        let cached = {
            if let Ok(guard) = CACHED_NOCTALIA_SOCK.lock() {
                guard.clone()
            } else {
                None
            }
        };

        if let Some(sock_path) = cached {
            if let Some(locked) = Self::query_noctalia_socket(&sock_path) {
                return Some(locked);
            }
            if let Ok(mut guard) = CACHED_NOCTALIA_SOCK.lock() {
                *guard = None;
            }
        }

        let run_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| {
            let uid = unsafe { libc::getuid() };
            format!("/run/user/{}", uid)
        });

        if let Ok(entries) = fs::read_dir(&run_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let s = name.to_string_lossy();
                if s.starts_with("noctalia-") && s.ends_with(".sock") && !s.contains("dmenu") {
                    let sock_path = entry.path();
                    if let Some(locked) = Self::query_noctalia_socket(&sock_path) {
                        if let Ok(mut guard) = CACHED_NOCTALIA_SOCK.lock() {
                            *guard = Some(sock_path);
                        }
                        return Some(locked);
                    }
                }
            }
        }
        None
    }

    fn query_noctalia_socket(path: &Path) -> Option<bool> {
        let mut stream = UnixStream::connect(path).ok()?;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(50)));
        stream.write_all(b"status").ok()?;
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let mut buf = [0u8; 512];
        let n = stream.read(&mut buf).ok()?;
        let resp = std::str::from_utf8(&buf[..n]).ok()?;
        if resp.contains("\"locked\": true") || resp.contains("\"locked\":true") {
            Some(true)
        } else if resp.contains("\"locked\": false") || resp.contains("\"locked\":false") {
            Some(false)
        } else {
            None
        }
    }

    /// Background deep check for session lock state
    pub fn check_session_locked_deep() -> bool {
        // 1. Direct Noctalia Wayland shell lock check
        if let Some(locked) = Self::check_noctalia_locked() {
            if locked {
                return true;
            }
        }

        // 2. Fast tmpfs check: systemd-logind session files (/run/systemd/sessions)
        if let Ok(entries) = fs::read_dir("/run/systemd/sessions") {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some() {
                    continue; // Skip .ref pipe files
                }
                if let Ok(content) = fs::read_to_string(&path) {
                    if content
                        .lines()
                        .any(|line| line == "LOCKED_HINT=1" || line == "LOCKED_HINT=yes")
                    {
                        return true;
                    }
                }
            }
        }

        // 3. O(1) cached locker PID check (avoids scanning 400+ /proc entries while locked)
        let cached_pid = CACHED_LOCKER_PID.load(Ordering::Relaxed);
        if cached_pid > 0 {
            let comm_path = format!("/proc/{}/comm", cached_pid);
            if let Ok(cmd) = fs::read_to_string(&comm_path) {
                if Self::is_locker_comm(&cmd) {
                    return true;
                }
            }
            CACHED_LOCKER_PID.store(0, Ordering::Relaxed);
        }

        // 4. Fallback /proc scan for standalone Wayland/X11 screen lockers
        if let Ok(entries) = fs::read_dir("/proc") {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let s = name.to_string_lossy();
                if s.bytes().all(|b| b.is_ascii_digit()) {
                    if let Ok(cmd) = fs::read_to_string(entry.path().join("comm")) {
                        if Self::is_locker_comm(&cmd) {
                            if let Ok(pid) = s.parse::<u32>() {
                                CACHED_LOCKER_PID.store(pid, Ordering::Relaxed);
                            }
                            return true;
                        }
                    }
                }
            }
        }

        false
    }

    /// Background helper to query gamemoded
    fn query_gamemode() -> bool {
        if let Ok(output) = Command::new("gamemoded").arg("-s").output() {
            if let Ok(s) = String::from_utf8(output.stdout) {
                return s.contains("is active");
            }
        }
        false
    }

    /// O(1) atomic poll with debouncing filter
    pub fn poll_state(&mut self) -> SessionState {
        let is_locked = self.locked_active_flag.load(Ordering::Relaxed);

        if let Some(explicit) = self.explicit_lock {
            if explicit && !is_locked {
                // Background worker detected user unlocked screen
                self.explicit_lock = None;
            }
        }

        let effective_locked = self.explicit_lock.unwrap_or(is_locked);

        let sample = SessionState {
            lid_closed: Self::check_lid_closed(),
            locked: effective_locked,
            gamemode: self.gamemode_active_flag.load(Ordering::Relaxed),
        };
        self.apply_debounce(sample)
    }

    #[inline]
    fn apply_debounce(&mut self, sample: SessionState) -> SessionState {
        if sample == self.pending {
            self.consecutive_matches = self.consecutive_matches.saturating_add(1);
            if self.consecutive_matches >= 2 {
                self.committed = sample;
            }
        } else {
            self.pending = sample;
            self.consecutive_matches = 1;
        }
        self.committed
    }

    /// Exposed for deterministic unit testing of the debouncing filter
    #[cfg(test)]
    pub fn debounce_sample_for_test(&mut self, sample: SessionState) -> SessionState {
        self.apply_debounce(sample)
    }
}

impl Drop for SessionSentinel {
    fn drop(&mut self) {
        self.worker_stop_flag.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_debounce_filtering() {
        let mut sentinel = SessionSentinel {
            committed: SessionState {
                lid_closed: false,
                locked: false,
                gamemode: false,
            },
            pending: SessionState {
                lid_closed: false,
                locked: false,
                gamemode: false,
            },
            consecutive_matches: 2,
            gamemode_active_flag: Arc::new(AtomicBool::new(false)),
            locked_active_flag: Arc::new(AtomicBool::new(false)),
            explicit_lock: None,
            worker_stop_flag: Arc::new(AtomicBool::new(true)),
        };

        let flicker = SessionState {
            lid_closed: false,
            locked: true,
            gamemode: false,
        };
        let state1 = sentinel.debounce_sample_for_test(flicker);
        assert!(!state1.locked);

        let state2 = sentinel.debounce_sample_for_test(flicker);
        assert!(state2.locked);

        let normal = SessionState {
            lid_closed: false,
            locked: false,
            gamemode: false,
        };
        let state3 = sentinel.debounce_sample_for_test(normal);
        assert!(state3.locked);

        let state4 = sentinel.debounce_sample_for_test(normal);
        assert!(!state4.locked);
    }

    #[test]
    fn test_debounce_no_u8_overflow() {
        let mut sentinel = SessionSentinel {
            committed: SessionState {
                lid_closed: false,
                locked: false,
                gamemode: false,
            },
            pending: SessionState {
                lid_closed: false,
                locked: false,
                gamemode: false,
            },
            consecutive_matches: 250,
            gamemode_active_flag: Arc::new(AtomicBool::new(false)),
            locked_active_flag: Arc::new(AtomicBool::new(false)),
            explicit_lock: None,
            worker_stop_flag: Arc::new(AtomicBool::new(true)),
        };
        let steady = SessionState {
            lid_closed: false,
            locked: false,
            gamemode: false,
        };
        for _ in 0..20 {
            let _ = sentinel.debounce_sample_for_test(steady);
        }
        assert_eq!(sentinel.consecutive_matches, u8::MAX);
    }
}