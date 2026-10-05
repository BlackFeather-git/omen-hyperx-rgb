use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use crate::hw::{read_all_zones, set_4zones};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StaticState {
    pub wasd: String,
    pub left: String,
    pub center: String,
    pub right: String,
}

pub fn get_config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".config").join("omen-rgb")
}

pub fn presets_file() -> PathBuf {
    get_config_dir().join("presets.json")
}

pub fn last_static_file() -> PathBuf {
    get_config_dir().join("last_static.json")
}

pub fn pid_file() -> PathBuf {
    get_config_dir().join("anim.pid")
}

pub fn save_current_static() -> io::Result<()> {
    fs::create_dir_all(get_config_dir())?;
    let zones = read_all_zones()?;
    let state = StaticState {
        wasd: zones[0].trim_start_matches('#').to_string(),
        left: zones[1].trim_start_matches('#').to_string(),
        center: zones[2].trim_start_matches('#').to_string(),
        right: zones[3].trim_start_matches('#').to_string(),
    };
    let json = serde_json::to_string_pretty(&state)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    fs::write(last_static_file(), json)?;
    Ok(())
}

pub fn restore_last_static() -> bool {
    let path = last_static_file();
    if !path.exists() {
        return false;
    }
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(state) = serde_json::from_str::<StaticState>(&content) {
            let _ = set_4zones(&state.wasd, &state.left, &state.center, &state.right);
            return true;
        }
    }
    false
}

pub fn load_user_presets() -> HashMap<String, [String; 4]> {
    let mut map = HashMap::new();
    let path = presets_file();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(user_map) = serde_json::from_str::<HashMap<String, serde_json::Value>>(&content) {
                for (name, val) in user_map {
                    if let Some(arr) = val.as_array() {
                        if arr.len() == 4 {
                            let z0 = arr[0].as_str().unwrap_or("000000").to_string();
                            let z1 = arr[1].as_str().unwrap_or("000000").to_string();
                            let z2 = arr[2].as_str().unwrap_or("000000").to_string();
                            let z3 = arr[3].as_str().unwrap_or("000000").to_string();
                            map.insert(name, [z0, z1, z2, z3]);
                        }
                    } else if let Some(hex) = val.as_str() {
                        map.insert(name, [hex.to_string(), hex.to_string(), hex.to_string(), hex.to_string()]);
                    }
                }
            }
        }
    }
    map
}

pub fn save_user_preset(name: &str) -> io::Result<()> {
    fs::create_dir_all(get_config_dir())?;
    let mut user_presets: HashMap<String, Vec<String>> = HashMap::new();
    let path = presets_file();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(existing) = serde_json::from_str(&content) {
                user_presets = existing;
            }
        }
    }

    let zones = read_all_zones()?;
    let z_vec = vec![
        zones[0].trim_start_matches('#').to_string(),
        zones[1].trim_start_matches('#').to_string(),
        zones[2].trim_start_matches('#').to_string(),
        zones[3].trim_start_matches('#').to_string(),
    ];
    user_presets.insert(name.to_lowercase(), z_vec);

    let json = serde_json::to_string_pretty(&user_presets)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    fs::write(path, json)?;
    Ok(())
}

pub fn is_anim_running() -> Option<i32> {
    let path = pid_file();
    if !path.exists() {
        return None;
    }
    let content = fs::read_to_string(&path).ok()?;
    let pid = content.trim().parse::<i32>().ok()?;
    
    // Check if process exists using kill(pid, 0) via libc
    let ret = unsafe { libc::kill(pid, 0) };
    if ret == 0 {
        Some(pid)
    } else {
        let _ = fs::remove_file(&path);
        None
    }
}

pub fn stop_animation() -> bool {
    if let Some(pid) = is_anim_running() {
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let _ = fs::remove_file(pid_file());
        restore_last_static();
        true
    } else {
        false
    }
}
