use std::fs;
use std::path::Path;
use std::process::Command;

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
}

impl SessionSentinel {
    pub fn new() -> Self {
        let initial = SessionState {
            lid_closed: Self::check_lid_closed(),
            locked: Self::check_session_locked(),
            gamemode: Self::check_gamemode_active(),
        };
        Self {
            committed: initial,
            pending: initial,
            consecutive_matches: 2,
        }
    }

    /// Fast path: check ACPI lid state without directory traversal
    pub fn check_lid_closed() -> bool {
        let lid0 = Path::new("/proc/acpi/button/lid/LID0/state");
        if lid0.exists() {
            if let Ok(content) = fs::read_to_string(lid0) {
                return content.contains("closed");
            }
        }

        // Fallback if named differently on other chassis (e.g. LID or LID1)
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

    /// Check if session is locked via Hyprlock or loginctl
    pub fn check_session_locked() -> bool {
        // Fast numeric /proc inspection for hyprlock/swaylock
        let lock_proc_running = if let Ok(entries) = fs::read_dir("/proc") {
            entries.flatten().any(|e| {
                let name = e.file_name();
                let s = name.to_string_lossy();
                if s.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(cmd) = fs::read_to_string(e.path().join("comm")) {
                        let trimmed = cmd.trim();
                        return trimmed == "hyprlock" || trimmed == "swaylock";
                    }
                }
                false
            })
        } else {
            false
        };

        if lock_proc_running {
            return true;
        }

        // Auto-session loginctl LockedHint query
        if let Ok(output) = Command::new("loginctl")
            .args(["show-session", "auto", "-p", "LockedHint", "--value"])
            .output()
        {
            if let Ok(s) = String::from_utf8(output.stdout) {
                return s.trim() == "yes";
            }
        }

        false
    }

    /// Check if Feral GameMode is currently active
    pub fn check_gamemode_active() -> bool {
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
            gamemode: Self::check_gamemode_active(),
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
}
