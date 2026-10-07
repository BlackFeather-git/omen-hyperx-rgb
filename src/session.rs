use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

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
}

impl SessionSentinel {
    pub fn new() -> Self {
        let gamemode_flag = Arc::new(AtomicBool::new(false));
        let flag_clone = Arc::clone(&gamemode_flag);

        // Background worker for gamemoded status check (relaxed 2-second interval)
        // Keeps the 30/15 FPS render loop completely free of any subprocess fork+exec overhead!
        thread::spawn(move || {
            loop {
                thread::sleep(Duration::from_secs(2));
                let active = Self::query_gamemode();
                flag_clone.store(active, Ordering::Relaxed);
            }
        });

        let initial = SessionState {
            lid_closed: Self::check_lid_closed(),
            locked: Self::check_session_locked(),
            gamemode: false,
        };

        Self {
            committed: initial,
            pending: initial,
            consecutive_matches: 2,
            gamemode_active_flag: gamemode_flag,
        }
    }

    /// Robust fallback chain: LID0 -> LID1 -> LID -> full directory scan
    pub fn check_lid_closed() -> bool {
        const LID_PATHS: &[&str] = &[
            "/proc/acpi/button/lid/LID0/state",
            "/proc/acpi/button/lid/LID1/state",
            "/proc/acpi/button/lid/LID/state",
        ];

        for &p in LID_PATHS {
            if Path::new(p).exists() {
                if let Ok(content) = fs::read_to_string(p) {
                    return content.contains("closed");
                }
            }
        }

        // Full directory traversal fallback if named differently
        if let Ok(entries) = fs::read_dir("/proc/acpi/button/lid") {
            for entry in entries.flatten() {
                let state_file = entry.path().join("state");
                if let Ok(content) = fs::read_to_string(state_file) {
                    if content.contains("closed") {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Zero-fork session lock detection:
    /// Checks /proc for hyprlock/swaylock AND /run/systemd/sessions for LOCKED_HINT
    pub fn check_session_locked() -> bool {
        // 1. Direct proc inspection for hyprlock / swaylock
        if let Ok(entries) = fs::read_dir("/proc") {
            let lock_proc = entries.flatten().any(|e| {
                let name = e.file_name();
                let s = name.to_string_lossy();
                if s.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(cmd) = fs::read_to_string(e.path().join("comm")) {
                        let trimmed = cmd.trim();
                        return trimmed == "hyprlock" || trimmed == "swaylock";
                    }
                }
                false
            });
            if lock_proc {
                return true;
            }
        }

        // 2. Direct logind session files in tmpfs (/run/systemd/sessions) - ZERO subprocess spawning!
        if let Ok(entries) = fs::read_dir("/run/systemd/sessions") {
            for entry in entries.flatten() {
                if let Ok(content) = fs::read_to_string(entry.path()) {
                    if content.lines().any(|line| line == "LOCKED_HINT=1" || line == "LOCKED_HINT=yes") {
                        return true;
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

    /// Poll state with 2-frame debouncing filter to eliminate transient flickers
    pub fn poll_state(&mut self) -> SessionState {
        let sample = SessionState {
            lid_closed: Self::check_lid_closed(),
            locked: Self::check_session_locked(),
            gamemode: self.gamemode_active_flag.load(Ordering::Relaxed),
        };

        if sample == self.pending {
            self.consecutive_matches += 1;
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
        if sample == self.pending {
            self.consecutive_matches += 1;
            if self.consecutive_matches >= 2 {
                self.committed = sample;
            }
        } else {
            self.pending = sample;
            self.consecutive_matches = 1;
        }
        self.committed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_debounce_filtering() {
        let mut sentinel = SessionSentinel {
            committed: SessionState { lid_closed: false, locked: false, gamemode: false },
            pending: SessionState { lid_closed: false, locked: false, gamemode: false },
            consecutive_matches: 2,
            gamemode_active_flag: Arc::new(AtomicBool::new(false)),
        };

        // Single transient flicker (e.g. 1 read saying locked)
        let flicker = SessionState { lid_closed: false, locked: true, gamemode: false };
        let state1 = sentinel.debounce_sample_for_test(flicker);
        // Should STILL be uncommitted (locked: false)
        assert_eq!(state1.locked, false);

        // Second consecutive agreeing read commits the state
        let state2 = sentinel.debounce_sample_for_test(flicker);
        assert_eq!(state2.locked, true);

        // Single transient drop back to false
        let normal = SessionState { lid_closed: false, locked: false, gamemode: false };
        let state3 = sentinel.debounce_sample_for_test(normal);
        // Remains locked until 2 consecutive reads confirm
        assert_eq!(state3.locked, true);

        let state4 = sentinel.debounce_sample_for_test(normal);
        assert_eq!(state4.locked, false);
    }
}
