use std::collections::HashMap;
use crate::config::load_user_static_presets;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresetColors {
    pub wasd: &'static str,
    pub left: &'static str,
    pub center: &'static str,
    pub right: &'static str,
}

impl PresetColors {
    #[allow(dead_code)]
    #[inline]
    pub const fn to_array(&self) -> [&'static str; 4] {
        [self.wasd, self.left, self.center, self.right]
    }
}

pub const BUILTIN_STATIC: &[(&str, PresetColors)] = &[
    // Signature Presets
    ("midnight-violet", PresetColors { wasd: "E0B3FF", left: "B36BFF", center: "6A2CFF", right: "2B0F6B" }),
    ("neon-fuchsia",    PresetColors { wasd: "FFFFFF", left: "DB1FFF", center: "7030EF", right: "090820" }),
    ("cyberpunk",       PresetColors { wasd: "00FFFF", left: "FF007F", center: "8B00FF", right: "FFE600" }),
    ("matrix",          PresetColors { wasd: "00FF00", left: "008000", center: "00FF33", right: "00CC44" }),
    ("fire",            PresetColors { wasd: "FFF0A0", left: "FFCC00", center: "FF5500", right: "CC0000" }),
    ("ice",             PresetColors { wasd: "FFFFFF", left: "80FFFF", center: "00BFFF", right: "0066CC" }),

    // Monochromes & Pure Baselines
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
    let user = load_user_static_presets();
    let mut map = HashMap::with_capacity(BUILTIN_STATIC.len() + user.len());

    for (name, p) in BUILTIN_STATIC {
        map.insert(
            name.to_string(),
            [
                p.wasd.to_string(),
                p.left.to_string(),
                p.center.to_string(),
                p.right.to_string(),
            ],
        );
    }

    for (k, v) in user {
        map.insert(k, v);
    }

    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_builtin_static_presets_count() {
        assert!(BUILTIN_STATIC.len() >= 14);
        let all = get_all_static_presets();
        assert!(all.contains_key("midnight-violet"));
        assert!(all.contains_key("off"));
    }
}
