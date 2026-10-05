#!/usr/bin/env python3
"""
omen-rgb: Surgical 4-Zone RGB Lighting CLI for HP OMEN / HyperX Laptops
"""

import sys
import os
import re
import json
import time
import math
import signal

SYSFS_BASE = "/sys/devices/platform/omen-hyperx-rgb"
USER_CONFIG_DIR = os.path.expanduser("~/.config/omen-rgb")
USER_PRESETS_FILE = os.path.join(USER_CONFIG_DIR, "presets.json")
PID_FILE = os.path.join(USER_CONFIG_DIR, "anim.pid")
LAST_STATIC_FILE = os.path.join(USER_CONFIG_DIR, "last_static.json")

BUILTIN_PRESETS = {
    # Raven's Favorites from Images
    "midnight-violet": {"wasd": "E0B3FF", "left": "B36BFF", "center": "6A2CFF", "right": "2B0F6B"},
    "neon-fuchsia":    {"wasd": "FFFFFF", "left": "DB1FFF", "center": "7030EF", "right": "090820"},

    # High-Contrast & Cyber Aesthetics
    "cyberpunk":       {"wasd": "00FFFF", "left": "FF007F", "center": "8B00FF", "right": "FFE600"},
    "matrix":          {"wasd": "00FF00", "left": "008000", "center": "00FF33", "right": "00CC44"},
    "tokyo-night":     {"wasd": "7AA2F7", "left": "BB9AF7", "center": "7DCFFF", "right": "F7768E"},
    "synthwave":       {"wasd": "FF71CE", "left": "01CDFE", "center": "05FFA1", "right": "B967FF"},
    "catppuccin":      {"wasd": "F5C2E7", "left": "CBA6F7", "center": "89B4FA", "right": "A6E3A1"},
    "nord":            {"wasd": "88C0D0", "left": "5E81AC", "center": "A3BE8C", "right": "B48EAD"},
    "dracula":         {"wasd": "FF79C6", "left": "8BE9FD", "center": "BD93F9", "right": "50FA7B"},
    "gruvbox":         {"wasd": "FB4934", "left": "FABD2F", "center": "B8BB26", "right": "83A598"},

    # Elemental & Ambiance
    "fire":            {"wasd": "FFF0A0", "left": "FFCC00", "center": "FF5500", "right": "CC0000"},
    "ice":             {"wasd": "FFFFFF", "left": "80FFFF", "center": "00BFFF", "right": "0066CC"},
    "deep-ocean":      {"wasd": "00FFFF", "left": "0080FF", "center": "001A99", "right": "000D4D"},
    "emerald":         {"wasd": "50FA7B", "left": "00FF88", "center": "00CC66", "right": "006633"},
    "blood":           {"wasd": "FF0000", "left": "CC0000", "center": "880000", "right": "440000"},

    # Monochromes & Primaries
    "white":           {"all": "FFFFFF"},
    "red":             {"all": "FF0000"},
    "green":           {"all": "00FF00"},
    "blue":            {"all": "0000FF"},
    "cyan":            {"all": "00FFFF"},
    "magenta":         {"all": "FF00FF"},
    "yellow":          {"all": "FFFF00"},
    "off":             {"all": "000000"},
}

ANIMATED_PRESETS = {
    "breathe-violet": ("breathe", ["6A2CFF", "0D0B1F", "0.06"]),
    "breathe-fuchsia": ("breathe", ["DB1FFF", "7030EF", "0.06"]),
    "violet-wave":     ("wave-palette", [["E0B3FF", "B36BFF", "6A2CFF", "2B0F6B"], "0.08"]),
    "cyber-wave":      ("wave", ["00FFFF", "FF007F", "0.09"]),
    "matrix-rain":     ("wave", ["00FF33", "002200", "0.10"]),
    "fire-pulse":      ("wave-palette", [["FFF0A0", "FFCC00", "FF5500", "CC0000"], "0.08"]),
    "aurora":          ("wave-palette", [["50FA7B", "8BE9FD", "BD93F9", "6A2CFF"], "0.06"]),
    "rainbow-wave":    ("rainbow", ["0.05"]),
}

def load_user_presets():
    if os.path.exists(USER_PRESETS_FILE):
        try:
            with open(USER_PRESETS_FILE, "r") as f:
                return json.load(f)
        except Exception as e:
            print(f"Warning: Failed to parse {USER_PRESETS_FILE}: {e}", file=sys.stderr)
    return {}

def get_all_presets():
    presets = dict(BUILTIN_PRESETS)
    user_presets = load_user_presets()
    for name, val in user_presets.items():
        if isinstance(val, list) and len(val) == 4:
            presets[name] = {"wasd": val[0], "left": val[1], "center": val[2], "right": val[3]}
        elif isinstance(val, dict):
            presets[name] = val
        elif isinstance(val, str):
            presets[name] = {"all": val}
    return presets

def clean_hex(color_str):
    color_str = color_str.strip().lstrip("#")
    if not re.fullmatch(r"[0-9a-fA-F]{6}", color_str):
        raise ValueError(f"Invalid hex color: {color_str}. Expected 6 hex characters (e.g. FF0000).")
    return color_str.upper()

def hex_to_rgb(hex_str):
    h = clean_hex(hex_str)
    return int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)

def rgb_to_hex(r, g, b):
    r = max(0, min(255, int(r)))
    g = max(0, min(255, int(g)))
    b = max(0, min(255, int(b)))
    return f"{r:02X}{g:02X}{b:02X}"

def write_node(node, val):
    path = os.path.join(SYSFS_BASE, node)
    if not os.path.exists(path):
        print(f"Error: Driver node {path} does not exist. Is omen_hyperx_rgb loaded?", file=sys.stderr)
        sys.exit(1)
    with open(path, "w") as f:
        f.write(str(val) + "\n")

def read_node(node):
    path = os.path.join(SYSFS_BASE, node)
    if not os.path.exists(path):
        return None
    with open(path, "r") as f:
        return f.read().strip()

def ansi_box(hex_col):
    if not hex_col or not hex_col.startswith("#") or len(hex_col) != 7:
        return "  "
    try:
        r = int(hex_col[1:3], 16)
        g = int(hex_col[3:5], 16)
        b = int(hex_col[5:7], 16)
        return f"\033[48;2;{r};{g};{b}m  \033[0m"
    except Exception:
        return "  "

def save_current_static():
    os.makedirs(USER_CONFIG_DIR, exist_ok=True)
    wasd = read_node("wasd")
    left = read_node("left")
    center = read_node("center")
    right = read_node("right")
    if wasd and left and center and right:
        data = {
            "wasd": wasd.lstrip("#"),
            "left": left.lstrip("#"),
            "center": center.lstrip("#"),
            "right": right.lstrip("#")
        }
        with open(LAST_STATIC_FILE, "w") as f:
            json.dump(data, f)

def restore_last_static():
    if os.path.exists(LAST_STATIC_FILE):
        try:
            with open(LAST_STATIC_FILE, "r") as f:
                data = json.load(f)
            for z in ("wasd", "left", "center", "right"):
                if z in data:
                    write_node(z, data[z])
            return True
        except Exception:
            pass
    return False

def is_anim_running():
    if os.path.exists(PID_FILE):
        try:
            with open(PID_FILE, "r") as f:
                pid = int(f.read().strip())
            os.kill(pid, 0)
            return pid
        except (OSError, ValueError):
            if os.path.exists(PID_FILE):
                try:
                    os.remove(PID_FILE)
                except OSError:
                    pass
    return None

def stop_animation():
    pid = is_anim_running()
    if pid:
        try:
            os.kill(pid, signal.SIGTERM)
            time.sleep(0.1)
        except OSError:
            pass
        if os.path.exists(PID_FILE):
            try:
                os.remove(PID_FILE)
            except OSError:
                pass
        restore_last_static()
        return True
    return False

def print_status():
    if not os.path.exists(SYSFS_BASE):
        print(f"Error: {SYSFS_BASE} not found. Is omen_hyperx_rgb kernel module loaded?")
        sys.exit(1)

    pid = is_anim_running()
    anim_status = f"\033[1;32mActive (PID {pid})\033[0m" if pid else "\033[1;30mNone (Static Mode)\033[0m"

    wasd = read_node("wasd")
    left = read_node("left")
    center = read_node("center")
    right = read_node("right")

    print("\033[1;36m=== HP OMEN / HyperX 4-Zone RGB Keyboard ===\033[0m")
    print(f"  \033[1mAnimation:          \033[0m {anim_status}")
    print(f"  \033[1mHardware Backlight: \033[0m Physical F9 button toggled")
    print(f"  \033[1mZone 0 (WASD):      \033[0m {ansi_box(wasd)} {wasd}")
    print(f"  \033[1mZone 1 (Left):      \033[0m {ansi_box(left)} {left}")
    print(f"  \033[1mZone 2 (Center):    \033[0m {ansi_box(center)} {center}")
    print(f"  \033[1mZone 3 (Right):     \033[0m {ansi_box(right)} {right}")

def set_preset(name):
    stop_animation()

    presets = get_all_presets()
    if name not in presets:
        avail = ", ".join(sorted(presets.keys()))
        print(f"Error: Unknown preset '{name}'.\nAvailable: {avail}", file=sys.stderr)
        sys.exit(1)

    cfg = presets[name]
    if "all" in cfg:
        val = clean_hex(cfg["all"])
        write_node("all", val)
    else:
        for z in ("wasd", "left", "center", "right"):
            if z in cfg:
                write_node(z, clean_hex(cfg[z]))

    print(f"✓ Applied preset '{name}'")
    print_status()

def save_current_as_preset(name):
    os.makedirs(USER_CONFIG_DIR, exist_ok=True)
    user_presets = load_user_presets()

    wasd = read_node("wasd").lstrip("#")
    left = read_node("left").lstrip("#")
    center = read_node("center").lstrip("#")
    right = read_node("right").lstrip("#")

    user_presets[name] = [wasd, left, center, right]
    with open(USER_PRESETS_FILE, "w") as f:
        json.dump(user_presets, f, indent=2)

    print(f"✓ Saved current keyboard colors as user preset '{name}' in {USER_PRESETS_FILE}")

def run_animation_loop(anim_type, args):
    def handle_sigterm(signum, frame):
        restore_last_static()
        if os.path.exists(PID_FILE):
            try:
                os.remove(PID_FILE)
            except OSError:
                pass
        sys.exit(0)

    signal.signal(signal.SIGTERM, handle_sigterm)
    signal.signal(signal.SIGINT, handle_sigterm)

    try:
        if anim_type == "breathe":
            c1_str = args[0] if len(args) > 0 else "6A2CFF"
            c2_str = args[1] if len(args) > 1 else "0D0B1F"
            spd = float(args[2]) if len(args) > 2 else 0.06
            r1, g1, b1 = hex_to_rgb(c1_str)
            r2, g2, b2 = hex_to_rgb(c2_str)

            t = 0.0
            while True:
                factor = (math.sin(t) + 1.0) / 2.0
                r = r2 + (r1 - r2) * factor
                g = g2 + (g1 - g2) * factor
                b = b2 + (b1 - b2) * factor
                write_node("all", rgb_to_hex(r, g, b))
                t += spd
                time.sleep(0.03)

        elif anim_type == "wave":
            c1_str = args[0] if len(args) > 0 else "00FFFF"
            c2_str = args[1] if len(args) > 1 else "DB1FFF"
            spd = float(args[2]) if len(args) > 2 else 0.09
            r1, g1, b1 = hex_to_rgb(c1_str)
            r2, g2, b2 = hex_to_rgb(c2_str)

            t = 0.0
            while True:
                for idx, z in enumerate(("wasd", "left", "center", "right")):
                    phase = t - (idx * 0.8)
                    factor = (math.sin(phase) + 1.0) / 2.0
                    r = r2 + (r1 - r2) * factor
                    g = g2 + (g1 - g2) * factor
                    b = b2 + (b1 - b2) * factor
                    write_node(z, rgb_to_hex(r, g, b))
                t += spd
                time.sleep(0.03)

        elif anim_type == "wave-palette":
            palette = args[0]
            spd = float(args[1]) if len(args) > 1 else 0.08
            colors = [hex_to_rgb(c) for c in palette]
            n = len(colors)

            t = 0.0
            while True:
                for z_idx, z in enumerate(("wasd", "left", "center", "right")):
                    pos = (t + z_idx) % n
                    i0 = int(pos) % n
                    i1 = (i0 + 1) % n
                    frac = pos - int(pos)
                    r = colors[i0][0] + (colors[i1][0] - colors[i0][0]) * frac
                    g = colors[i0][1] + (colors[i1][1] - colors[i0][1]) * frac
                    b = colors[i0][2] + (colors[i1][2] - colors[i0][2]) * frac
                    write_node(z, rgb_to_hex(r, g, b))
                t += spd
                time.sleep(0.04)

        elif anim_type == "rainbow":
            spd = float(args[0]) if len(args) > 0 else 0.05
            t = 0.0
            while True:
                for z_idx, z in enumerate(("wasd", "left", "center", "right")):
                    phase = t - (z_idx * 0.7)
                    r = (math.sin(phase) + 1.0) / 2.0 * 255
                    g = (math.sin(phase + 2.094) + 1.0) / 2.0 * 255
                    b = (math.sin(phase + 4.188) + 1.0) / 2.0 * 255
                    write_node(z, rgb_to_hex(r, g, b))
                t += spd
                time.sleep(0.03)

    except Exception:
        pass
    finally:
        restore_last_static()
        if os.path.exists(PID_FILE):
            try:
                os.remove(PID_FILE)
            except OSError:
                pass

def start_animation_daemon(anim_type, args, desc, foreground=False):
    stop_animation()
    save_current_static()

    if foreground:
        print(f"Starting {desc} in foreground (Press Ctrl+C to stop)...")
        try:
            run_animation_loop(anim_type, args)
        except KeyboardInterrupt:
            pass
        restore_last_static()
        print("\n✓ Restored previous static color.")
        print_status()
        return

    pid = os.fork()
    if pid == 0:
        os.setsid()
        with open(PID_FILE, "w") as f:
            f.write(str(os.getpid()))
        # Detach file descriptors
        devnull = open(os.devnull, "wb")
        os.dup2(devnull.fileno(), sys.stdin.fileno())
        os.dup2(devnull.fileno(), sys.stdout.fileno())
        os.dup2(devnull.fileno(), sys.stderr.fileno())
        run_animation_loop(anim_type, args)
        sys.exit(0)
    else:
        print(f"✓ Started sustaining animation '{desc}' in background (PID {pid})")
        print("  Run 'omen-rgb animate stop' or choose any static preset to stop.")

def print_help():
    presets = get_all_presets()
    p_names = ", ".join(sorted(presets.keys()))
    a_names = ", ".join(sorted(ANIMATED_PRESETS.keys()))
    print(f"""omen-rgb - Modern HP OMEN 4-Zone RGB Lighting Controller

Usage:
  omen-rgb status                   Show current RGB status & colors
  omen-rgb all <hex>                Set all zones to <hex> color
  omen-rgb wasd <hex>               Set WASD keys (Zone 0)
  omen-rgb left <hex>               Set Left cluster (Zone 1)
  omen-rgb center <hex>             Set Center cluster (Zone 2)
  omen-rgb right <hex>              Set Right / Numpad (Zone 3)
  omen-rgb <z0> <z1> <z2> <z3>      Set all 4 zones in one command
  omen-rgb preset <name>            Apply static lighting preset
  omen-rgb save <name>              Save current 4-zone state as custom preset

Animations (Run in background automatically):
  omen-rgb animate <preset>         Run animated preset in background
  omen-rgb animate stop             Stop active animation & restore static colors
  omen-rgb animate breathe <c1> [c2] Custom breathing animation
  omen-rgb animate wave <c1> [c2]   Custom wave animation
  omen-rgb animate --fg <preset>    Run animation in foreground (Ctrl+C to stop)

Static Presets:
  {p_names}

Animated Presets:
  {a_names}

Custom Presets:
  Saved in ~/.config/omen-rgb/presets.json

Examples:
  omen-rgb midnight-violet
  omen-rgb neon-fuchsia
  omen-rgb animate breathe-violet
  omen-rgb animate violet-wave
  omen-rgb animate cyber-wave
  omen-rgb animate rainbow-wave
  omen-rgb animate stop
""")

def main():
    if len(sys.argv) < 2 or sys.argv[1] in ("-h", "--help", "help"):
        print_help()
        sys.exit(0)

    cmd = sys.argv[1].lower()

    if cmd == "status":
        print_status()
        return

    if cmd in ("wasd", "left", "center", "right", "all"):
        stop_animation()
        if len(sys.argv) < 3:
            print(f"Error: Missing color hex code for '{cmd}'", file=sys.stderr)
            sys.exit(1)
        val = clean_hex(sys.argv[2])
        write_node(cmd, val)
        print(f"✓ Set {cmd} to #{val}")
        return

    if cmd in ("preset", "profile"):
        if len(sys.argv) < 3:
            print("Error: Missing preset name.", file=sys.stderr)
            sys.exit(1)
        name = sys.argv[2].lower()
        if name in ANIMATED_PRESETS:
            anim_type, args = ANIMATED_PRESETS[name]
            start_animation_daemon(anim_type, args, name)
        else:
            set_preset(name)
        return

    if cmd == "save":
        if len(sys.argv) < 3:
            print("Error: Missing preset name to save.", file=sys.stderr)
            sys.exit(1)
        save_current_as_preset(sys.argv[2].lower())
        return

    if cmd in ("animate", "anim"):
        if len(sys.argv) < 3:
            avail = ", ".join(sorted(ANIMATED_PRESETS.keys()))
            print(f"Usage: omen-rgb animate <preset|breathe|wave|rainbow|stop>\nAnimated Presets: {avail}", file=sys.stderr)
            sys.exit(1)

        sub = sys.argv[2].lower()

        if sub in ("stop", "kill"):
            if stop_animation():
                print("✓ Animation stopped. Restored previous static color.")
            else:
                print("No animation was running.")
            print_status()
            return

        foreground = False
        arg_offset = 2
        if sub in ("--fg", "-f", "--foreground"):
            foreground = True
            if len(sys.argv) < 4:
                print("Error: Missing animation name after --fg", file=sys.stderr)
                sys.exit(1)
            sub = sys.argv[3].lower()
            arg_offset = 3

        if sub in ANIMATED_PRESETS:
            anim_type, args = ANIMATED_PRESETS[sub]
            start_animation_daemon(anim_type, args, sub, foreground=foreground)
            return

        if sub in ("breathe", "wave", "rainbow"):
            extra_args = sys.argv[arg_offset + 1:]
            start_animation_daemon(sub, extra_args, f"custom {sub}", foreground=foreground)
            return

        print(f"Error: Unknown animation '{sub}'. Available: {', '.join(sorted(ANIMATED_PRESETS.keys()))}", file=sys.stderr)
        sys.exit(1)

    # Check if 4 colors given directly: omen-rgb E0B3FF B36BFF 6A2CFF 2B0F6B
    if len(sys.argv) == 5:
        stop_animation()
        z0 = clean_hex(sys.argv[1])
        z1 = clean_hex(sys.argv[2])
        z2 = clean_hex(sys.argv[3])
        z3 = clean_hex(sys.argv[4])
        write_node("wasd", z0)
        write_node("left", z1)
        write_node("center", z2)
        write_node("right", z3)
        print(f"✓ Staged 4 zones: #{z0}, #{z1}, #{z2}, #{z3}")
        print_status()
        return

    # Check if single hex given directly: omen-rgb 00FFFF
    if re.fullmatch(r"#?[0-9a-fA-F]{6}", sys.argv[1]):
        stop_animation()
        val = clean_hex(sys.argv[1])
        write_node("all", val)
        print(f"✓ Set all zones to #{val}")
        return

    # Direct preset shortcut: omen-rgb breathe-violet / omen-rgb midnight-violet
    if cmd in ANIMATED_PRESETS:
        anim_type, args = ANIMATED_PRESETS[cmd]
        start_animation_daemon(anim_type, args, cmd)
        return

    all_presets = get_all_presets()
    if cmd in all_presets:
        set_preset(cmd)
        return

    print(f"Error: Unknown command or preset '{sys.argv[1]}'. Run 'omen-rgb --help' for usage.", file=sys.stderr)
    sys.exit(1)

if __name__ == "__main__":
    main()
