# hyperx-rgb

**Native Linux Platform Driver & Userspace Controller for HP OMEN / HyperX 4-Zone RGB Keyboards**

*Version 0.1.0 · Linux x86_64 · Kernel Module (C/DKMS) + Native Rust Userspace · Zero Bloat · Sub-5MB Resident*

---

> [!WARNING]
> **HARDWARE COMPATIBILITY & SCOPE**  
> This driver was developed, calibrated, and hardware-verified specifically on:
> - **Machine Model:** HP HyperX OMEN Gaming Laptop 15-ga0xxx
> - **Motherboard ID:** `8EDC` (BIOS `F.06`+)
> - **WMI GUID:** `5FB7F034-2C63-45E9-BE91-3D44E2C707E4` (Command `0x020009`)
> - **Platform:** Linux only (x86_64, tested on kernels 6.12.x through 7.x)
>
> Other HP Omen models utilizing the same HyperX 4-zone embedded controller may work, but standard OpenRGB or older `hp-wmi` implementations do not support this hardware. This driver touches **only lighting registers**—it contains zero fan, thermal, or voltage logic.

---

## 1. Overview & Architecture

On Windows, controlling the 4-zone RGB keyboard requires the proprietary HP OMEN Gaming Hub, which consumes over 800 MB of RAM with continuous telemetry and background services. On Linux, standard tools fail to address the newer WMI protocol used on upgraded motherboards.

`hyperx-rgb` provides a complete, surgical, open-source replacement operating entirely in Linux kernel and userspace:

```text
┌────────────────────────────────────────────────────────────────────────┐
│                        HARDWARE ARCHITECTURE                           │
├────────────────────────────────────────────────────────────────────────┤
│ 1. Linux Kernel Platform Driver (omen_hyperx_rgb.ko)                  │
│       ├── Registered platform device: /sys/devices/platform/omen-hyperx-rgb│
│       ├── Mutex-protected ACPI WMI transactions                        │
│       ├── Atomic 4-zone commit via single sysfs write node (/zones)     │
│       ├── ACPI Sleep/Resume hooks: restores hardware state on S3 wake  │
│       └── Frame deduplication engine (avoids redundant WMI bus calls)  │
│                                                                        │
│ 2. Userspace Daemon & CLI Engine (hyperx-rgb in Rust)                  │
│       ├── Persistent file descriptor cache (0 syscall churn at 30 FPS) │
│       ├── Perceptual OKLCH color-space blending (no muddy gray dips)   │
│       ├── Hot-reloading user presets via ~/.config/hyperx-rgb/presets.json│
│       ├── Audio-reactive integration via CAVA pipe                     │
│       └── Rootless access via udev rules for group 'wheel'             │
└────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Physical Keyboard Zone Mapping

The keyboard is divided into four physical lighting zones across the chassis:

```text
┌──────────────┬──────────────────┬──────────────────┬──────────────┐
│ Zone 1: LEFT │   Zone 0: WASD   │  Zone 2: CENTER  │ Zone 3: RIGHT│
│ (Left Alpha) │ (Cluster & Keys) │  (Middle Alpha)  │  (Num/Nav)   │
└──────────────┴──────────────────┴──────────────────┴──────────────┘
```

*Note: In sysfs and IPC frames, the array index order is strictly `[WASD, LEFT, CENTER, RIGHT]`.*

---

## 3. Quick Start & Installation

### Prerequisites
- Linux kernel 6.x or 7.x with `CONFIG_ACPI_WMI` enabled
- Kernel headers matching your running kernel (`linux-headers`, `linux-cachyos-headers`, etc.)
- Rust toolchain 1.75+ (`cargo`, `rustc`)
- GCC or Clang/LLVM build toolchain

### Single-Command Build & Install

```bash
# Clone the repository
git clone https://github.com/BlackFeather-git/omen-hyperx-rgb.git
cd omen-hyperx-rgb

# Build kernel module and userspace CLI
make all

# Install kernel module, udev rules, and CLI binary to /usr/local/bin
sudo make install-all
```

The udev rules (`99-omen-hyperx-rgb.rules`) grant `0664` read/write permissions on the sysfs nodes to members of the `wheel` group, enabling completely rootless userspace operation.

### DKMS Automatic Kernel Rebuilds (Optional)

To automatically rebuild the kernel module whenever your distribution updates the Linux kernel:

```bash
sudo dkms add .
sudo dkms build omen-hyperx-rgb/0.1.0
sudo dkms install omen-hyperx-rgb/0.1.0
```

---

## 4. CLI Usage & Commands

The `hyperx-rgb` command-line utility controls both static colors and kinematic animations:

### Static Colors
```bash
# Set all zones to a single color
hyperx-rgb set red
hyperx-rgb set 00FFFF

# Set individual zones independently (WASD, Left, Center, Right)
hyperx-rgb set 00FFFF FF007F 8B00FF 00FF66

# Turn keyboard lighting off
hyperx-rgb off
```

### Built-in Static Presets
```bash
hyperx-rgb set midnight-violet
hyperx-rgb set cyberpunk
hyperx-rgb set matrix
hyperx-rgb set fire
hyperx-rgb set ice
```

### Kinematic Animations (30 FPS / 60 FPS)
```bash
# Start continuous wave animations
hyperx-rgb anim violet-wave
hyperx-rgb anim rainbow-wave
hyperx-rgb anim matrix-rain
hyperx-rgb anim cyber-wave

# Start subtle breathing or pulse animations
hyperx-rgb anim breathe-violet
hyperx-rgb anim heartbeat
hyperx-rgb anim solar-flare

# Stop background animation daemon
hyperx-rgb stop
```

### Hardware Status
```bash
hyperx-rgb status
```
Outputs the active driver version, current hex color per physical zone, daemon PID, and audio visualizer state.

---

## 5. Custom Presets Schema

Users can define arbitrary static palettes and animations by creating `~/.config/hyperx-rgb/presets.json`. The engine hot-reloads this file without restarting background daemons.

A starter template is provided in [`presets.json`](presets.json):

```json
{
  // Example: Custom 4-Zone Static Palette [WASD, Left, Center, Right]
  "custom-neon": [
    "00FFFF",
    "FF007F",
    "8B00FF",
    "00FF66"
  ],

  // Example: Continuous Wave Animation in Perceptual OKLCH Space
  "ocean-breeze": {
    "type": "wave",
    "colors": [
      "001F3F",
      "0074D9",
      "7FDBFF",
      "39CCCC",
      "0074D9",
      "001F3F"
    ],
    "speed": 0.04,
    "direction": "ltr",
    "curve": "sine",
    "color_space": "oklch",
    "floor": 0.08
  },

  // Example: Keyframed Sequence Animation
  "amber-pulse": {
    "type": "sequence",
    "speed": 0.05,
    "curve": "sine",
    "color_space": "oklch",
    "keyframes": [
      { "at": 0.00, "zones": ["1A0A00", "331400", "4D1F00", "1A0A00"], "ease": "sine" },
      { "at": 0.50, "zones": ["FF9E00", "FF6B00", "FFB703", "FF9E00"], "ease": "spring" },
      { "at": 1.00, "zones": ["1A0A00", "331400", "4D1F00", "1A0A00"], "ease": "sine" }
    ]
  }
}
```

---

## 6. Architecture & System Contracts (For Contributors & AI Agents)

When submitting patches or modifying the codebase, adhere strictly to these invariants:

1. **Isolation Invariant:**  
   Never issue WMI queries outside command `0x020009` (HPWMI_FOURZONE). Fan speed registers, thermal tables, and power profiles on modern Omen motherboards are handled by separate EC paths and must not be touched.

2. **ACPI Power Management Contract:**  
   The platform driver pairs `omen_rgb_resume()` directly into `dev_pm_ops`. On system wake from S3/S4 sleep states, the kernel driver automatically re-commits the cached hardware zone state to the EC before userspace resumes.

3. **Atomic Sysfs Node:**  
   Writes to `/sys/devices/platform/omen-hyperx-rgb/zones` must format all 4 zones into a single string (`HEX0 HEX1 HEX2 HEX3`). This issues a single WMI transaction rather than four separate calls, preventing bus contention and tearing.

4. **Perceptual Color Space (OKLCH):**  
   The Rust userspace animation engine utilizes cylindrical OKLCH with achromatic hue locking for color transitions. Standard sRGB linear interpolation causes severe luminance dips (muddy gray/brown intermediate frames) on keyboard LEDs.

5. **Memory & Syscall Budget:**  
   The userspace binary maintains an open file descriptor to the sysfs node and rewinds via `seek(Start(0))` rather than executing `open()` and `close()` on each frame. Allocations inside the 30 FPS render loop must remain bounded to zero heap allocations.

---

## 7. Automated Testing

Verify the complete userspace test suite (43 unit tests covering OKLCH math, IPC protocols, and hardware pacing):

```bash
cargo test
```

Check code formatting and strict linter rules:

```bash
cargo clippy --all-targets -- -D warnings
```

---

## 8. License & Disclaimers

- **Kernel Module (`omen_hyperx_rgb.c`):** Licensed under the **GNU General Public License v2.0 (GPL-2.0)**.
- **Userspace Daemon & CLI (`src/`):** Licensed under the **MIT License**.

*Disclaimer: This project is an independent open-source hardware driver. It is not affiliated with, sponsored by, or endorsed by HP Inc. or HyperX.*
