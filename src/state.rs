use std::fs;
use std::io;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};

use crate::config::get_config_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppState {
    pub mode: String,          // "static" or "animated"
    pub preset: String,        // "midnight-violet", "violet-wave", etc.
    pub colors: [String; 4],   // Active 4 zone hex colors
    pub cava_enabled: bool,
    pub power_enabled: bool,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            mode: "static".to_string(),
            preset: "midnight-violet".to_string(),
            colors: [
                "E0B3FF".to_string(),
                "B36BFF".to_string(),
                "6A2CFF".to_string(),
                "2B0F6B".to_string(),
            ],
            cava_enabled: false,
            power_enabled: true,
        }
    }
}

pub fn state_file() -> PathBuf {
    get_config_dir().join("state.json")
}

pub fn load_state() -> AppState {
    let path = state_file();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(st) = serde_json::from_str::<AppState>(&content) {
                return st;
            }
        }
    }
    AppState::default()
}

pub fn save_state(st: &AppState) -> io::Result<()> {
    fs::create_dir_all(get_config_dir())?;
    let json = serde_json::to_string_pretty(st)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    fs::write(state_file(), json)
}
