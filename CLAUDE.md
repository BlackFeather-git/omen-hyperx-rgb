# Architecture, Commands & Invariants for hyperx-rgb

## High-Level Commands
- Run all unit tests: `cargo test`
- Run strict linter: `cargo clippy --all-targets -- -D warnings`
- Build kernel module & CLI: `make all`
- Build CLI release binary only: `cargo build --release`
- Install kernel module, udev rules & binary: `sudo make install-all`
- Clean kernel build artifacts: `make clean-kmod`

## Hardware & Architecture Constraints
- **Target Hardware:** HP HyperX OMEN 15-ga0xxx (Motherboard `8EDC`, BIOS `F.06`+)
- **ACPI WMI GUID:** `5FB7F034-2C63-45E9-BE91-3D44E2C707E4`
- **Subcmd:** `0x020009` (`HPWMI_FOURZONE`)
- **Zone Order:** Physical index mapping is strictly `[WASD (0), Left (1), Center (2), Right (3)]`.
- **Atomic Node:** Always write 4 hex values space-separated to `/sys/devices/platform/omen-hyperx-rgb/zones` to minimize WMI bus roundtrips.

## Non-Negotiable Invariants
1. **Zero Thermal/Fan Interference:** Never add or execute WMI commands related to fans, thermals, or performance modes. Modern Omen ECs handle thermals on separate paths; touching them can cause thermal instability.
2. **ACPI Resume Preservation:** The driver hook `omen_rgb_resume` must restore the last cached zone state upon waking from S3/S4 sleep.
3. **Perceptual Color Transitions:** All multi-color animations must interpolate in OKLCH cylindrical color space (`color.rs`) with achromatic hue locking to avoid muddy gray drops on physical LEDs.
4. **Zero-Allocation Render Loops:** In userspace (`src/anim.rs` and `src/hw.rs`), the 30 FPS animation loop must reuse open file descriptors (`seek(Start(0))`) and avoid heap string allocations per frame.
