use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;
use serde::{Deserialize, Serialize};

use crate::config::get_config_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppState {
    pub mode: String,          // "static" or "animated"
    pub preset: String,        // "midnight-violet", "chromatic-odyssey", etc.
    pub colors: [String; 4],   // Active 4 zone hex colors [WASD, Left, Center, Right]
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

/// Atomically persists application state via tempfile write + fsync + atomic rename
pub fn save_state(st: &AppState) -> io::Result<()> {
    let path = state_file();
    let dir = get_config_dir();
    fs::create_dir_all(&dir)?;
    
    let json = serde_json::to_string_pretty(st).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    let temp_path = dir.join(format!(".tmp.state.{}.json", std::process::id()));
    
    // 1. Write data to temp file and fsync
    let mut file = File::create(&temp_path)?;
    file.write_all(json.as_bytes())?;
    file.sync_all()?;
    drop(file);
    
    // 2. Atomically rename over the real file
    fs::rename(&temp_path, &path)?;
    
    // 3. Sync the parent directory to guarantee the rename survives power loss
    if let Ok(dir_file) = File::open(&dir) {
        let _ = dir_file.sync_all();
    }
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_state_default() {
        let st = AppState::default();
        assert_eq!(st.mode, "static");
        assert_eq!(st.preset, "midnight-violet");
        assert_eq!(st.colors.len(), 4);
    }
}