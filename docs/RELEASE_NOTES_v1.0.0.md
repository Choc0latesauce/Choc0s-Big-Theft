# Choc0's Big Theft (CBT) — v1.0.0

First public release of **Choc0's Big Theft (CBT)** by choc0 — a standalone Windows x64 DirectX 12 runtime, custom launcher, and built-in **Director Mode** cheat menu for GTA VI (Xbox Series build `1.0.2.1`).

> **No game files are included.** Supply your own `game_scarlett_master.exe` via `CBT-Launcher.exe`.

---

## Downloads

| Edition | GPU | Size | SHA-256 |
|---|---|---|---|
| **`CBT-AMD-v1.0.0-win64.zip`** | AMD Radeon (RX 6000 / 7000 / 9000) | 124.85 MB | `75ef327e4bfcc86f93b6a173d6251c0b49e6b33fa1107181bc958620d018735c` |
| **`CBT-NVIDIA-v1.0.0-win64.zip`** | NVIDIA GeForce (RTX 3000 / 4000 / 5000) | 90.20 MB | `1058788083fd77b58c436668827c2cc9b7bd1a10639a035733814a925bb3de67` |

---

## What's Included in v1.0.0

- **CBT Launcher (`CBT-Launcher.exe`):**
  - Clean dark WPF UI with Console Profile (`Series X` / `Series S`), Resolution (`720p–4K`), Upscaler Quality, Frame Generation, FPS Cap, Hardware Ray Tracing, Dynamic VRAM, `Input Mode` (`Auto` / `Mouse & Keyboard` / `Controller`), and `Hide Console Window` (default ON).
  - **Built-in Discord Rich Presence** (zero configuration, auto-clears on exit).
  - **NVIDIA `NV Heap 2GB` button** (prevents `0x887A0005` crashes when entering buildings).
- **Director Mode (`F4` or `LB + RB + Y`):**
  - **Player & Wanted:** God Mode, Refill Health & Armor, Infinite Stamina, Never Ragdoll, Clear / Never Wanted / Set Wanted Stars (`0–5`).
  - **Real Money Transactions:** Wallet Cash (`+$5,000`, `Max $20,000`, `Auto-Refill Wallet`) and **BuckMe Bank** deposits (`+$10k` / `+$100k` / `+$1M` / `Max BuckMe Bank`) using GTA VI's native transaction ledger.
  - **Stats & Modifiers:** Live Stat Gain Rate (`0.25×–10×`), Stat Decay Rate (`0× No Decay` – `2×`), Stamina Drain/Recharge multipliers, `0–100` attribute controls, and `Max All Player Stats`.
  - **Vehicles, Weapons, World & Teleport:** Live Leonida Vehicle Spawner, 6-slot Weapon Loadout, Infinite Ammo / No Reload, Weather, Time of Day, Moon Gravity, Traffic/Ped Density, Waypoint Teleport + 5 custom slots.
- **Visual & Stability Fixes:**
  - `D16_S8` headlight shadow bias scaling (`256×`) for clean night shadows.
  - Sharp streamed signs, billboards & props recovery (Vodka `#4020`).
  - Portable `x86-64-v3` Fat-LTO builds with automatic config path sanitization.

---

## Performance
- **30+ FPS locked on mid-range+ hardware *before* Frame Generation** (`60 FPS` with 2× FSR/DLSS FG; up to `90–120 FPS` on RTX 50-series with 3×/4× MFG).
- Smooth `33.3 ms` frame pacing at 1440p FSR Quality + Hardware Ray Tracing on mid-range 16 GB GPUs (e.g. RX 7800 XT + Ryzen 7 5800X), with zero Director Mode overhead when closed.

---

## Quick Setup
1. Extract the ZIP for your GPU (`CBT-AMD` or `CBT-NVIDIA`).
2. Run **`CBT-Launcher.exe`** and pick your `game_scarlett_master.exe`.
3. *(NVIDIA users)* Click **`NV Heap 2GB`** once before your first launch.
4. Click **`PLAY CBT`**. Full guide in [`docs/SETUP.md`](https://github.com/Choc0latesauce/Choc0s-Big-Theft/blob/master/docs/SETUP.md).
