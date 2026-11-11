use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::color::Color;
use crate::harmonizer::{HarmonyMode, PaletteHarmonizer};
use crate::hw::write_zones_atomic;

/// Scans SDDM system configuration files in priority order to determine the active theme:
/// 1. `/usr/lib/sddm/sddm.conf.d/*.conf`
/// 2. `/etc/sddm.conf.d/*.conf` (sorted alphanumerically)
/// 3. `/etc/sddm.conf`
pub fn detect_sddm_theme() -> Option<String> {
    let mut config_files = Vec::new();

    // 1. Vendor configs
    if let Ok(entries) = fs::read_dir("/usr/lib/sddm/sddm.conf.d") {
        let mut paths: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map_or(false, |ext| ext == "conf"))
            .collect();
        paths.sort();
        config_files.extend(paths);
    }

    // 2. Admin drop-in configs
    if let Ok(entries) = fs::read_dir("/etc/sddm.conf.d") {
        let mut paths: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map_or(false, |ext| ext == "conf"))
            .collect();
        paths.sort();
        config_files.extend(paths);
    }

    // 3. Primary admin config
    let primary = PathBuf::from("/etc/sddm.conf");
    if primary.exists() {
        config_files.push(primary);
    }

    let mut current_theme = None;

    for path in config_files {
        if let Ok(content) = fs::read_to_string(&path) {
            if let Some(t) = parse_sddm_theme_from_str(&content) {
                current_theme = Some(t);
            }
        }
    }

    current_theme
}

/// Parses `Current=<theme>` inside the `[Theme]` section of an SDDM configuration string
pub fn parse_sddm_theme_from_str(ini: &str) -> Option<String> {
    let mut in_theme = false;
    let mut theme = None;

    for line in ini.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = &trimmed[1..trimmed.len() - 1].trim();
            in_theme = section.eq_ignore_ascii_case("Theme");
            continue;
        }

        if in_theme && trimmed.to_ascii_lowercase().starts_with("current") {
            if let Some((_, val)) = trimmed.split_once('=') {
                let clean = val.trim().trim_matches('"').trim_matches('\'').trim();
                if !clean.is_empty() {
                    theme = Some(clean.to_string());
                }
            }
        }
    }

    theme
}

/// Dynamically resolves a 4-zone lighting palette [WASD, Left, Center, Right] matching the active SDDM theme.
pub fn get_sddm_palette(theme_name: &str) -> [Color; 4] {
    // 1. Explicit theme choreography for first-class supported themes
    if theme_name == "slytherin-legacy" {
        return [
            Color::new(16, 185, 129),  // Zone 0 (WASD): #10B981 Emerald Glow / Lumos Accent
            Color::new(10, 46, 26),    // Zone 1 (Left): #0A2E1A Deep Emerald Chamber
            Color::new(110, 130, 121), // Zone 2 (Center): #6E8279 Serpent Silver Inlay
            Color::new(6, 64, 37),     // Zone 3 (Right): #064025 Abyssal Green Perimeter
        ];
    }

    let theme_dir = Path::new("/usr/share/sddm/themes").join(theme_name);
    let theme_conf = theme_dir.join("theme.conf");

    // 2. Parse theme.conf key-value mappings
    if theme_conf.exists() {
        if let Ok(content) = fs::read_to_string(&theme_conf) {
            let mut kv: HashMap<String, String> = HashMap::new();
            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('#') || trimmed.starts_with(';') {
                    continue;
                }
                if let Some((k, v)) = trimmed.split_once('=') {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'').trim();
                    kv.insert(key, val.to_string());
                }
            }

            // A. Check for 4-zone explicit keys
            if let (Some(w), Some(l), Some(c), Some(r)) = (
                kv.get("wasd").and_then(|h| Color::from_hex(h).ok()),
                kv.get("left").and_then(|h| Color::from_hex(h).ok()),
                kv.get("center").and_then(|h| Color::from_hex(h).ok()),
                kv.get("right").and_then(|h| Color::from_hex(h).ok()),
            ) {
                return [w, l, c, r];
            }

            // B. Check for multi-attribute pairings
            let accent = kv.get("accentcolor").and_then(|h| Color::from_hex(h).ok());
            let main = kv.get("maincolor").and_then(|h| Color::from_hex(h).ok())
                .or_else(|| kv.get("color").and_then(|h| Color::from_hex(h).ok()));
            let container = kv.get("containercolor").and_then(|h| Color::from_hex(h).ok());

            if let (Some(acc), Some(m)) = (accent, main) {
                let c = container.unwrap_or(m);
                return [acc, m, c, acc];
            }

            // C. Single accent or primary color -> Harmonize into 4 zones
            for key in &[
                "accentcolor",
                "color",
                "primarycolor",
                "deepemeraldcolor",
                "highlightcolor",
                "maincolor",
            ] {
                if let Some(val) = kv.get(*key) {
                    if let Ok(seed) = Color::from_hex(val) {
                        return PaletteHarmonizer::generate(HarmonyMode::Analogous, &seed);
                    }
                }
            }

            // D. Any hex code found in theme.conf
            for val in kv.values() {
                if let Ok(seed) = Color::from_hex(val) {
                    if seed != Color::BLACK && seed != Color::WHITE {
                        return PaletteHarmonizer::generate(HarmonyMode::Analogous, &seed);
                    }
                }
            }
        }
    }

    // 3. Fallback scan Main.qml for primary accent hex definitions
    let main_qml = theme_dir.join("Main.qml");
    if main_qml.exists() {
        if let Ok(content) = fs::read_to_string(&main_qml) {
            let mut hex_counts: HashMap<String, usize> = HashMap::new();
            for word in content.split(|c: char| !c.is_ascii_alphanumeric() && c != '#') {
                if word.starts_with('#') && word.len() == 7 {
                    let hex = &word[1..];
                    if let Ok(c) = Color::from_hex(hex) {
                        let brightness = (c.r as u32 + c.g as u32 + c.b as u32) / 3;
                        if brightness > 30 && brightness < 240 {
                            *hex_counts.entry(hex.to_ascii_uppercase()).or_insert(0) += 1;
                        }
                    }
                }
            }
            if let Some((most_common, _)) = hex_counts.into_iter().max_by_key(|&(_, count)| count) {
                if let Ok(seed) = Color::from_hex(&most_common) {
                    return PaletteHarmonizer::generate(HarmonyMode::Analogous, &seed);
                }
            }
        }
    }

    // 4. Default graceful fallback: Slytherin / Emerald Glow
    [
        Color::new(16, 185, 129),
        Color::new(10, 46, 26),
        Color::new(110, 130, 121),
        Color::new(6, 64, 37),
    ]
}

/// Applies active SDDM theme lighting directly to keyboard hardware.
pub fn apply_sddm_theme() -> io::Result<[Color; 4]> {
    let theme_name = detect_sddm_theme().unwrap_or_else(|| "slytherin-legacy".to_string());
    let palette = get_sddm_palette(&theme_name);

    write_zones_atomic(&palette)?;

    println!(
        "✓ Synchronized keyboard RGB to SDDM theme '{}' -> [WASD=#{}, Left=#{}, Center=#{}, Right=#{}]",
        theme_name,
        palette[0].to_hex(),
        palette[1].to_hex(),
        palette[2].to_hex(),
        palette[3].to_hex()
    );

    Ok(palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_sddm_theme_from_str() {
        let conf = r#"
[General]
DisplayServer=wayland

[Theme]
Current=slytherin-legacy
CursorTheme=Bibata-Modern-Classic
"#;
        assert_eq!(parse_sddm_theme_from_str(conf), Some("slytherin-legacy".to_string()));
    }

    #[test]
    fn test_slytherin_legacy_palette_exact() {
        let palette = get_sddm_palette("slytherin-legacy");
        assert_eq!(palette[0], Color::new(16, 185, 129));
        assert_eq!(palette[1], Color::new(10, 46, 26));
        assert_eq!(palette[2], Color::new(110, 130, 121));
        assert_eq!(palette[3], Color::new(6, 64, 37));
    }

    #[test]
    fn test_pixel_cyberpunk_palette() {
        let palette = get_sddm_palette("pixel-cyberpunk");
        assert_eq!(palette.len(), 4);
        // Palette should be based on cyan/blue (#6BA4E8)
        assert!(palette[0].b > palette[0].r);
    }
}
