use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};
use crate::hw::{read_all_zones, set_4zones};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StaticState {
    pub wasd: String,
    pub left: String,
    pub center: String,
    pub right: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Keyframe {
    pub at: f64,
    pub zones: Vec<String>,
    #[serde(default)]
    pub ease: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SecondaryWave {
    pub colors: Vec<String>,
    #[serde(default)]
    pub speed_multiplier: Option<f64>,
    #[serde(default)]
    pub opacity: Option<f64>,
    #[serde(default)]
    pub direction: Option<String>,
    #[serde(default)]
    pub curve: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum UserPresetValue {
    Array(Vec<String>),
    Solid(String),
    Animated {
        #[serde(rename = "type")]
        anim_type: String,
        colors: Option<Vec<String>>,
        speed: Option<f64>,
        direction: Option<String>,
        curve: Option<String>,
        color_space: Option<String>,
        floor: Option<f64>,
        blend: Option<String>,
        secondary: Option<SecondaryWave>,
        keyframes: Option<Vec<Keyframe>>,
    },
}

pub fn get_config_dir() -> PathBuf {
    let home = if let Ok(sudo_u) = std::env::var("SUDO_USER") {
        if !sudo_u.is_empty() {
            format!("/home/{}", sudo_u)
        } else {
            std::env::var("HOME").unwrap_or_else(|_| ".".to_string())
        }
    } else {
        std::env::var("HOME").unwrap_or_else(|_| ".".to_string())
    };

    let modern = PathBuf::from(&home).join(".config").join("hyperx-rgb");
    let legacy = PathBuf::from(&home).join(".config").join("omen-rgb");

    if modern.exists() {
        modern
    } else if legacy.exists() {
        // Transparent auto-migration from legacy omen-rgb
        if fs::create_dir_all(&modern).is_ok() {
            for entry in &["presets.json", "state.json", "last_static.json", "cava.conf"] {
                let src = legacy.join(entry);
                let dst = modern.join(entry);
                if src.exists() && !dst.exists() {
                    let _ = fs::copy(&src, &dst);
                }
            }
            modern
        } else {
            legacy
        }
    } else {
        let _ = fs::create_dir_all(&modern);
        modern
    }
}

pub fn presets_file() -> PathBuf {
    get_config_dir().join("presets.json")
}

pub fn presets_file_path() -> PathBuf {
    presets_file()
}

pub fn last_static_file() -> PathBuf {
    get_config_dir().join("last_static.json")
}

pub fn pid_file() -> PathBuf {
    get_config_dir().join("hyperx-rgb.pid")
}

/// State-machine JSON comment stripper.
/// Handles URLs (http://), escaped quotes (\"), and full line comments.
pub fn strip_json_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_string = false;
    let mut escape_next = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if escape_next {
            out.push(c);
            escape_next = false;
            continue;
        }

        match c {
            '\\' if in_string => {
                out.push(c);
                escape_next = true;
            }
            '"' => {
                out.push(c);
                in_string = !in_string;
            }
            '/' if !in_string => {
                if chars.peek() == Some(&'/') {
                    // Consume until newline
                    while let Some(&next_c) = chars.peek() {
                        if next_c == '\n' {
                            break;
                        }
                        chars.next();
                    }
                } else {
                    out.push(c);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// Durable atomic file persistence (temp file + fsync + rename + parent dir fsync)
fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;

    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    let temp_path = dir.join(format!(".tmp.{}.{}", std::process::id(), file_name));

    let mut file = File::create(&temp_path)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);

    fs::rename(&temp_path, path)?;

    if let Ok(dir_file) = File::open(dir) {
        let _ = dir_file.sync_all();
    }
    Ok(())
}

pub fn save_static_state(colors: &[String; 4]) -> io::Result<()> {
    let state = StaticState {
        wasd: colors[0].trim_start_matches('#').to_string(),
        left: colors[1].trim_start_matches('#').to_string(),
        center: colors[2].trim_start_matches('#').to_string(),
        right: colors[3].trim_start_matches('#').to_string(),
    };
    let json = serde_json::to_string_pretty(&state)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    atomic_write(&last_static_file(), json.as_bytes())
}

#[allow(dead_code)]
pub fn save_current_static() -> io::Result<()> {
    let zones = read_all_zones()?;
    save_static_state(&zones)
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

pub fn load_all_user_presets() -> HashMap<String, UserPresetValue> {
    let path = presets_file();
    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            let clean_json = strip_json_comments(&content);
            if let Ok(user_map) = serde_json::from_str::<HashMap<String, UserPresetValue>>(&clean_json) {
                return user_map;
            }
        }
    }
    HashMap::new()
}

pub fn load_user_static_presets() -> HashMap<String, [String; 4]> {
    let mut map = HashMap::new();
    for (name, val) in load_all_user_presets() {
        match val {
            UserPresetValue::Array(arr) if arr.len() == 4 => {
                map.insert(name, [arr[0].clone(), arr[1].clone(), arr[2].clone(), arr[3].clone()]);
            }
            UserPresetValue::Solid(hex) => {
                map.insert(name, [hex.clone(), hex.clone(), hex.clone(), hex]);
            }
            _ => {}
        }
    }
    map
}

pub fn save_user_preset(name: &str) -> io::Result<()> {
    let path = presets_file();
    let mut raw_map: HashMap<String, serde_json::Value> = HashMap::new();

    if path.exists() {
        if let Ok(content) = fs::read_to_string(&path) {
            let clean = strip_json_comments(&content);
            if let Ok(existing) = serde_json::from_str(&clean) {
                raw_map = existing;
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
    raw_map.insert(name.to_lowercase(), serde_json::json!(z_vec));

    let json = serde_json::to_string_pretty(&raw_map)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    atomic_write(&path, json.as_bytes())
}

pub fn is_anim_running() -> Option<i32> {
    let path = pid_file();
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let legacy_path = PathBuf::from(&home).join(".config").join("omen-rgb").join("anim.pid");

    let check_path = if path.exists() {
        path
    } else if legacy_path.exists() {
        legacy_path
    } else {
        return None;
    };

    let content = fs::read_to_string(&check_path).ok()?;
    let pid = content.trim().parse::<i32>().ok()?;

    let ret = unsafe { libc::kill(pid, 0) };
    if ret == 0 {
        Some(pid)
    } else {
        let err = io::Error::last_os_error();
        // EPERM means process exists but is owned by another user (e.g. root)
        if err.raw_os_error() == Some(libc::EPERM) {
            Some(pid)
        } else {
            let _ = fs::remove_file(&check_path);
            None
        }
    }
}

pub fn stop_animation() -> bool {
    if let Some(pid) = is_anim_running() {
        unsafe {
            libc::kill(pid, libc::SIGTERM);
        }
        // Fast polling: wait up to 100ms in 5ms intervals
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            if unsafe { libc::kill(pid, 0) } != 0 {
                break;
            }
        }
        let _ = fs::remove_file(pid_file());
        restore_last_static();
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_json_comments_basic() {
        let input = r#"
        {
            // this is a line comment
            "key": "value", // inline comment
            "url": "http://example.com" // url with slashes
        }
        "#;
        let stripped = strip_json_comments(input);
        assert!(!stripped.contains("this is a line comment"));
        assert!(!stripped.contains("inline comment"));
        assert!(stripped.contains("http://example.com"));
    }
}
