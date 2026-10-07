use std::fs;
use std::process::Command;

pub struct SessionSentinel {
    is_lid_closed: bool,
    is_locked: bool,
    is_gamemode: bool,
}

impl SessionSentinel {
    pub fn new() -> Self {
        Self {
            is_lid_closed: false,
            is_locked: false,
            is_gamemode: false,
        }
    }

    /// Check ACPI lid switch state (/proc/acpi/button/lid/LID0/state or similar)
    pub fn check_lid_closed() -> bool {
        // Read directly from sysfs/procfs with zero process spawning overhead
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

    /// Check if session is currently locked via loginctl or hyprlock
    pub fn check_session_locked() -> bool {
        // Quick check: is hyprlock or swaylock running?
        let hyprlock_running = fs::read_dir("/proc")
            .map(|entries| {
                entries.flatten().any(|e| {
                    if let Ok(cmd) = fs::read_to_string(e.path().join("comm")) {
                        cmd.trim() == "hyprlock" || cmd.trim() == "swaylock"
                    } else {
                        false
                    }
                })
            })
            .unwrap_or(false);

        if hyprlock_running {
            return true;
        }

        // Check loginctl LockedHint
        if let Ok(output) = Command::new("loginctl")
            .args(["show-session", "2", "-p", "LockedHint", "--value"])
            .output()
        {
            if let Ok(s) = String::from_utf8(output.stdout) {
                return s.trim() == "yes";
            }
        }

        false
    }

    /// Check if Feral GameMode is currently engaged
    pub fn check_gamemode_active() -> bool {
        if let Ok(output) = Command::new("gamemoded").arg("-s").output() {
            if let Ok(s) = String::from_utf8(output.stdout) {
                return s.contains("is active");
            }
        }
        false
    }

    pub fn poll_state(&mut self) -> (bool, bool, bool) {
        self.is_lid_closed = Self::check_lid_closed();
        self.is_locked = Self::check_session_locked();
        self.is_gamemode = Self::check_gamemode_active();
        (self.is_lid_closed, self.is_locked, self.is_gamemode)
    }
}
