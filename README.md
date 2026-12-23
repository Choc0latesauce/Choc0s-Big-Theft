<p align="center">
  <img src="docs/assets/cbt-logo.jpg" alt="Choc0's Big Theft Logo" width="220">
</p>

<h1 align="center">Choc0's Big Theft (CBT)</h1>

<h2 align="center">The Best of the Best</h2>

<p align="center">
  <strong>Custom Windows x64 DirectX 12 Runtime, Launcher &amp; In-Game Director Mode for GTA VI (Xbox Series 1.0.2.1)</strong><br>
  <em>By choc0</em>
</p>

<p align="center">
  <a href="https://github.com/Choc0latesauce/Choc0s-Big-Theft/releases/tag/v1.0.0"><img src="https://img.shields.io/badge/Release-v1.0.0-ff2a85?style=flat-square" alt="Release v1.0.0"></a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64%20DX12-00d2ff?style=flat-square" alt="Platform">
  <img src="https://img.shields.io/badge/GPU-AMD%20Radeon%20%7C%20NVIDIA%20GeForce-8a2be2?style=flat-square" alt="GPU Support">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0--or--later-2ecc71?style=flat-square" alt="License"></a>
</p>

---

> **Important:** **No game files are included** in this repository or its releases. You must supply your own legally obtained copy of `game_scarlett_master.exe` (Xbox Series build `1.0.2.1`).

---

## Preview

<p align="center">
  <img src="docs/assets/launcher.png" alt="CBT Launcher" width="760"><br>
  <em>CBT Launcher — Dedicated AMD &amp; NVIDIA editions with Display, Upscaling, Performance, Input Mode &amp; Discord Rich Presence</em>
</p>

<p align="center">
  <img src="docs/assets/director-mode.jpg" alt="Director Mode In-Game" width="760"><br>
  <em>Built-in Director Mode (<code>F4</code> / <code>LB + RB + Y</code>) — 6,820 live native handlers, Vehicle Spawner, real Wallet &amp; BuckMe Bank, and Stat Modifiers</em>
</p>

---

## Highlights

### 1. Dedicated CBT Launcher (`CBT-Launcher.exe`)
- **Separate AMD & NVIDIA Editions:** Pre-configured bundles (`CBT-AMD` with AMD FidelityFX FSR 3/4 DLLs; `CBT-NVIDIA` with Authenticode-verified NVIDIA Streamline v2.14.16 DLSS/FG DLLs).
- **Clean Dark UI:** One-click controls for Console Profile (`Series X` / `Series S`), Output Resolution (`720p` – `4K`), Upscaler Quality, Frame Generation (`Off` / `2×` / `3×` / `4×`), FPS Cap, Hardware Ray Tracing, Dynamic VRAM, and Input Mode (`Auto` / `Mouse & Keyboard` / `Controller`).
- **Built-In Discord Rich Presence:** Automatically displays your active session on Discord with zero extra setup (and clears cleanly on exit).
- **NVIDIA Stability Tool (`NV Heap 2GB`):** One-click NVIDIA driver shader-heap profile (`2048 MiB`) built into the NVIDIA launcher to prevent `0x887A0005` crashes when entering interiors/buildings.
- **Portable Configs:** Automatically sanitizes copied configs so sharing a bundle never breaks on another PC.

### 2. Built-In **Director Mode** (`Cheats by choc0`)
Press **`F4`** (keyboard) or **`LB + RB + Y`** (Xbox controller) anytime in-game — zero FPS impact when closed, full input isolation when open:
- **Player:** God Mode, Refill Health & Armor, Infinite Stamina, Fast Run/Swim, Super Jump, Never Ragdoll.
- **Wanted Level:** Clear Wanted Level, Never Wanted (Lock at 0), Set Wanted Stars (`0–5`).
- **Money (Real Native Transactions):**
  - **Wallet Cash:** Add `+$5,000`, Max Wallet (`$20,000` game pocket cap), and **Auto-Refill Wallet ($20k)** toggle.
  - **BuckMe Bank:** Real bank deposits (`+$10,000`, `+$100,000`, `+$1,000,000`, `Max BuckMe Bank`) up to your story account limit — updates the HUD natively and is 100% spendable.
- **Weapons:** Give All Weapons (full 6-slot Leonida loadout), Infinite Ammo, No Reload, Explosive Ammo, Explosive Melee.
- **Vehicle Spawner & Mods:** Live async vehicle spawner (Cheetah Classic, Banshee GTS, Gauntlet Hellfire, Emerus, Furia, Tempesta, Dominator, Coquette), Repair, Vehicle God Mode, Boost, Flip Upright.
- **World & Atmosphere:** Weather presets, Time of Day, Freeze Time, Moon Gravity, Traffic & Pedestrian Density (`0%–200%`).
- **Teleport:** Teleport to Map Waypoint + 5 persistent custom saved locations.
- **Stats & Modifiers:** Live Stat Gain Rate (`0.25×–10×`), Stat Loss/Decay Rate (`0× No Decay` – `2×`), Stamina Drain/Recharge multipliers, individual attribute editing (`0–100`), and **Max All Player Stats**.

### 3. Visual & Stability Improvements
- **Headlight Shadow Ripples Fix (`D16_S8`):** Scales 16-bit depth bias (`256×`) when hosted as `D24_UNORM_S8_UINT` for clean nighttime vehicle shadows.
- **Sharp Streamed Signs & Props:** Recovers missing retained mip levels/slices on full 2D/3D streamed texture reads so billboards, road signs, and props stay crisp.
- **Dynamic VRAM Governor:** 4-stage automatic VRAM residency management for smooth driving without memory-pressure collapses.

---

## Performance

- **30+ FPS locked on mid-range and above hardware *before* Frame Generation** — delivering a smooth **60 FPS** with 2× FSR/DLSS Frame Generation (and up to **90–120 FPS** on NVIDIA RTX 50-series with 3×/4× Multi-Frame Generation).
- **Reference 1440p Benchmark (Ryzen 7 5800X + RX 7800 XT 16 GB, Series X profile, FSR Quality + Hardware RT):** Locked **30.0 FPS** base (`33.3 ms` frame pacing, `~6 ms` CPU prepare) → locked **60 FPS** with 2× FSR FG, zero pipeline hitches after initial cache warmup.
- **Zero-Overhead Overlays:** Director Mode uses a single atomic check when closed (`0.0 ms` frametime impact), and disk-backed PSO caching (`cbt-cache`) keeps subsequent launches fast.

---

## Quick Start

1. Download the release ZIP matching your GPU from the **[Releases Page](https://github.com/Choc0latesauce/Choc0s-Big-Theft/releases/tag/v1.0.0)**:
   - **AMD Radeon GPUs:** `CBT-AMD-v1.0.0-win64.zip`
   - **NVIDIA GeForce GPUs:** `CBT-NVIDIA-v1.0.0-win64.zip`
2. Extract the ZIP to a folder of your choice (e.g., `C:\Games\CBT\`).
3. Double-click **`CBT-Launcher.exe`**.
4. Click **`...`** next to **Game Executable** and select your `game_scarlett_master.exe`.
5. *(NVIDIA users only)* Click **`NV Heap 2GB`** once to prevent building-entry crashes.
6. Click **`PLAY CBT`**.

> See **[docs/SETUP.md](docs/SETUP.md)** for the full step-by-step guide, first-launch shader cache notes, Director Mode controls, and troubleshooting.

---

## In-Game Controls

| Shortcut | Action |
|---|---|
| **`F4`** or **`LB + RB + Y`** | Toggle **Director Mode** cheat menu |
| **Arrow Keys / Numpad 8-2-4-6 / D-Pad** | Navigate Director Mode |
| **`Enter` / `Num5` / `A`** | Select / Toggle option |
| **`Backspace` / `Esc` / `B`** | Go back / Close Director Mode |
| **`F1` / `F10`** | Runtime graphics & upscaler settings menu |
| **`F3`** | Toggle real-time performance & VRAM overlay |

---

## System Requirements

- **OS:** Windows 10 (2004+) or Windows 11 (64-bit)
- **CPU:** x86-64-v3 (AVX2 required — Ryzen 3000+ / Intel 8th Gen+ recommended)
- **GPU:** DirectX 12 Ultimate capable GPU with **8 GB+ VRAM** (12–16 GB recommended for 1440p + Ray Tracing)
  - **AMD:** RX 6000 / 7000 / 9000 series (Adrenalin 25.x+ recommended; FSR 3.1 / FSR 4 upscaling + 2× FSR FG)
  - **NVIDIA:** RTX 3000 / 4000 / 5000 series (latest Game Ready driver; DLSS + DLSS Frame Gen; 3×/4× MFG on RTX 50-series)
- **RAM:** 16 GB minimum (32 GB recommended)
- **Storage:** Fast NVMe SSD recommended for texture streaming & shader cache

---

## Building from Source

Requires **Windows x64**, the Rust toolchain pinned in [`rust-toolchain.toml`](rust-toolchain.toml), and the built-in .NET Framework 4.8 C# compiler (`csc.exe`, included with Windows).

```powershell
# Build local native-CPU edition (stages to E:\GTA_VI\CBT or target\cbt-windows-x64):
powershell -NoProfile -ExecutionPolicy Bypass -File .\build-cbt.ps1 -Target local

# Build portable x86-64-v3 AMD + NVIDIA release bundles:
powershell -NoProfile -ExecutionPolicy Bypass -File .\build-cbt.ps1 -Target all
```

---

## License & Credits

**Choc0's Big Theft (CBT)** is free software licensed under the **GNU General Public License v3.0 or later** — see [`LICENSE`](LICENSE) for the full text and [`NOTICE`](NOTICE) for full upstream and third-party attributions.
