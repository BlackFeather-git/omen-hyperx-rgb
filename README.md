# omen-hyperx-rgb

High-performance, isolated Linux kernel driver and CLI controller for the **HP HyperX OMEN 15-ga0xxx (Board ID 8EDC)** 4-Zone RGB keyboard.

Developed from the ground up for modern CachyOS / Arch Linux with Clang / LLVM and ThinLTO kernel builds.

---

## 🎯 Hardware Target & Key Breakthrough

- **Chassis:** HP HyperX OMEN 15-ga0xxx (Board ID `8EDC`, BIOS `F.06`)
- **CPU / GPU:** Intel Core 7 240H / NVIDIA GeForce RTX 5050 Mobile (Blackwell)
- **Keyboard Architecture:** `AT Translated Set 2 keyboard` (`serio0` / `i8042`) backed by an Embedded Controller (EC) communicating over ACPI WMI GUID `5FB7F034-2C63-45e9-BE91-3D44E2C707E4`.
- **Protocol Discovery:** On this modern platform, keyboard lighting is dispatched via **Command `0x00020009` Subcommand 11 (`0x0B`)** with Target `0x01` (Keyboard). This bypasses the legacy timeouts and freezes associated with Subcommands 3, 5, and 7, executing in **~10.8 ms** with zero keyboard matrix stalls and completely defeating the factory autonomous demo breathing loop.

---

## 🗺️ Physical Zone Mapping

Verified physically via live hardware testing:

| Zone | Sysfs Node | Physical Keys Covered |
| :--- | :--- | :--- |
| **Zone 0** | `/sys/devices/platform/omen-hyperx-rgb/wasd` | **Dedicated WASD keys** |
| **Zone 1** | `/sys/devices/platform/omen-hyperx-rgb/left` | **Left Cluster** (`Esc`-`F4`, `~`-`5`, `Tab`, `Caps`, `Shift`, `Ctrl`, `Fn`, `Win`, `Alt`) |
| **Zone 2** | `/sys/devices/platform/omen-hyperx-rgb/center` | **Center Cluster** (`F5`-`F8`, `6`-`0`, `Y`-`P`, `H`-`Enter`, `N`-`M`, Space) |
| **Zone 3** | `/sys/devices/platform/omen-hyperx-rgb/right` | **Right Cluster / Numpad** (`F9`-`F12`, `PrtSc`-`Del`, Numpad `0`-`9`, Arrow keys) |

---

## ⚡ Features & Invariants

1. **Zero Fan Interference:** Strictly operates on lighting command `0x00020009`. Never touches gaming/fan command `0x00020008`.
2. **Instant Execution:** Subcommand 11 handshake completes in ~10-11 ms without blocking the EC core.
3. **No Background Daemons:** Pure kernel driver with direct sysfs exposure. No heavy userland services consuming RAM or CPU.
4. **Non-Root Control:** Bundled udev rule grants `wheel` group write access to sysfs nodes.
5. **DKMS Autoinstall:** Survives kernel updates automatically.

---

## 🛠️ Installation & DKMS

### 1. Build & Install via DKMS
```bash
sudo dkms add -m omen-hyperx-rgb -v 1.0
sudo dkms build -m omen-hyperx-rgb -v 1.0
sudo dkms install -m omen-hyperx-rgb -v 1.0
```

### 2. Enable Autoload on Boot
```bash
echo "omen_hyperx_rgb" | sudo tee /etc/modules-load.d/omen-hyperx-rgb.conf
```

### 3. Install CLI & Udev Rules
```bash
sudo cp omen-rgb /usr/local/bin/
sudo chmod +x /usr/local/bin/omen-rgb
sudo cp 99-omen-hyperx-rgb.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

---

## 🎮 CLI Usage (`omen-rgb`)

A zero-dependency Python CLI tool is installed at `/usr/local/bin/omen-rgb`:

```bash
# Check current live status & colors (with ANSI truecolor squares)
omen-rgb status

# Set all 4 zones to one color
omen-rgb all 00FFFF       # Ice Blue
omen-rgb all FF0000       # Solid Red

# Set individual zones independently
omen-rgb wasd FF0000      # Make WASD red
omen-rgb left 9400D3      # Make left purple
omen-rgb center FF8C00    # Make center orange
omen-rgb right 00FF00     # Make numpad green

# Set all 4 zones in one shot: <wasd> <left> <center> <right>
omen-rgb 00FFFF 9400D3 FF8C00 00FF00

# Apply curated presets
omen-rgb preset cyberpunk
omen-rgb preset matrix
omen-rgb preset fire
omen-rgb preset ice
omen-rgb preset nord
omen-rgb preset dracula
omen-rgb preset off

# Adjust brightness (0 - 100%)
omen-rgb brightness 80
```

---

## 📁 Sysfs Interface

The driver exposes direct control files under `/sys/devices/platform/omen-hyperx-rgb/`:

- `wasd` / `zone0`: Read/write 6-char hex (`RRGGBB`)
- `left` / `zone1`: Read/write 6-char hex
- `center` / `zone2`: Read/write 6-char hex
- `right` / `zone3`: Read/write 6-char hex
- `all`: Write 6-char hex to set all zones simultaneously
- `brightness`: Read/write `0` to `100`
- `mode_status`: Read EC mode (`0x01` = Static mode active)
