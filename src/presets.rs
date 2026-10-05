use std::collections::HashMap;
use crate::config::load_user_static_presets;

pub struct PresetColors {
    pub wasd: &'static str,
    pub left: &'static str,
    pub center: &'static str,
    pub right: &'static str,
}

pub const BUILTIN_STATIC: &[(&str, PresetColors)] = &[
    // Raven's Favorites
    ("midnight-violet", PresetColors { wasd: "E0B3FF", left: "B36BFF", center: "6A2CFF", right: "2B0F6B" }),
    ("neon-fuchsia",    PresetColors { wasd: "FFFFFF", left: "DB1FFF", center: "7030EF", right: "090820" }),

    // High-Contrast & Cyber Aesthetics
    ("cyberpunk",       PresetColors { wasd: "00FFFF", left: "FF007F", center: "8B00FF", right: "FFE600" }),
    ("matrix",          PresetColors { wasd: "00FF00", left: "008000", center: "00FF33", right: "00CC44" }),
    ("tokyo-night",     PresetColors { wasd: "7AA2F7", left: "BB9AF7", center: "7DCFFF", right: "F7768E" }),
    ("synthwave",       PresetColors { wasd: "FF71CE", left: "01CDFE", center: "05FFA1", right: "B967FF" }),
    ("catppuccin",      PresetColors { wasd: "F5C2E7", left: "CBA6F7", center: "89B4FA", right: "A6E3A1" }),
    ("nord",            PresetColors { wasd: "88C0D0", left: "5E81AC", center: "A3BE8C", right: "B48EAD" }),
    ("dracula",         PresetColors { wasd: "FF79C6", left: "8BE9FD", center: "BD93F9", right: "50FA7B" }),
    ("gruvbox",         PresetColors { wasd: "FB4934", left: "FABD2F", center: "B8BB26", right: "83A598" }),

    // Elemental & Ambiance
    ("fire",            PresetColors { wasd: "FFF0A0", left: "FFCC00", center: "FF5500", right: "CC0000" }),
    ("ice",             PresetColors { wasd: "FFFFFF", left: "80FFFF", center: "00BFFF", right: "0066CC" }),
    ("deep-ocean",      PresetColors { wasd: "00FFFF", left: "0080FF", center: "001A99", right: "000D4D" }),
    ("emerald",         PresetColors { wasd: "50FA7B", left: "00FF88", center: "00CC66", right: "006633" }),
    ("blood",           PresetColors { wasd: "FF0000", left: "CC0000", center: "880000", right: "440000" }),

    // Monochromes & Primaries
    ("white",           PresetColors { wasd: "FFFFFF", left: "FFFFFF", center: "FFFFFF", right: "FFFFFF" }),
    ("red",             PresetColors { wasd: "FF0000", left: "FF0000", center: "FF0000", right: "FF0000" }),
    ("green",           PresetColors { wasd: "00FF00", left: "00FF00", center: "00FF00", right: "00FF00" }),
    ("blue",            PresetColors { wasd: "0000FF", left: "0000FF", center: "0000FF", right: "0000FF" }),
    ("cyan",            PresetColors { wasd: "00FFFF", left: "00FFFF", center: "00FFFF", right: "00FFFF" }),
    ("magenta",         PresetColors { wasd: "FF00FF", left: "FF00FF", center: "FF00FF", right: "FF00FF" }),
    ("yellow",          PresetColors { wasd: "FFFF00", left: "FFFF00", center: "FFFF00", right: "FFFF00" }),
    ("off",             PresetColors { wasd: "000000", left: "000000", center: "000000", right: "000000" }),
];

pub fn get_all_static_presets() -> HashMap<String, [String; 4]> {
    let mut map = HashMap::new();
    for (name, p) in BUILTIN_STATIC {
        map.insert(
            name.to_string(),
            [p.wasd.to_string(), p.left.to_string(), p.center.to_string(), p.right.to_string()],
        );
    }
    let user = load_user_static_presets();
    for (k, v) in user {
        map.insert(k, v);
    }
    map
}
