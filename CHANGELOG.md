# Changelog

All notable changes to **Choc0's Big Theft (CBT)** are documented here.

## [v1.1.2] — 2026-12-26

### Fixed
- **NVIDIA DLSS Upscaler & DLSS Frame Generation:** `dlss.rs` now automatically detects `<exe_dir>\dlss\` when `LARP_DLSS_PATH` is unset, and `CBT-Launcher.exe` sets `LARP_DLSS_PATH` and `LARP_STREAMLINE_DIR` to `<baseDir>\dlss\` whenever present so `nvngx_dlss.dll` and `nvngx_dlssg.dll` load immediately on NVIDIA GPUs.
- **Character Stats Maxing (Strength, Cardio & Focus):** `Max All Player Stats` now updates Jason's and Lucia's real `ScriptCharacterPhysique` training records (Strength, Cardio, Focus, body shape), syncs `STATS::STAT_ID` counters, and applies Muscle (`29`), Max Health (`30`), and Max Stamina (`31`) character rewards in addition to the 10 ped attributes.

## [v1.1.1] — 2026-12-24

### Changed
- **In-Game BuckMe Toast Restyle:** Redesigned the BuckMe payment toast to match GTA VI's native rounded dark-charcoal notification pill — circular `choc0` avatar with overlapping vibrant purple `b` badge, bold white sender name (`choc0`), and clean `$X,XXX` amount (without "Pending").

## [v1.1.0] — 2026-12-24

### Added
- **BuckMe Transfer Toast Overlay (`From: choc0`):** Compact D3D12 notification card in the top-right corner (below the cash/bank HUD) with purple-to-pink accent trim, `[b]` badge, comma-formatted deposit amount, and smooth 4.5 s fade-in/hold/fade-out whenever a BuckMe Bank deposit lands.
- **Director Mode Vehicle Upgrades:**
  - **Unlock / Bypass Key Cloner:** Clears door locks and both powertrain immobilizer flags so any modern vehicle starts immediately without the Key Cloner.
  - **Remove Vehicle Tracker:** Strips basic, integrated, advanced, and military trackers off stolen or spawned vehicles.
  - **Auto-Unlocked & Tracker-Free Spawns:** Newly spawned vehicles are automatically unlocked and stripped of trackers.
  - **Refuel Vehicle (100%) & Infinite Fuel** toggle.
- **Ryzen 9 7950X + RTX 4090 Edition (`build-cbt-7950x-4090.ps1`):** Dedicated `znver4` (Zen 4 / AVX-512) Fat-LTO build and `CBT_VENDOR_NVIDIA_4090` launcher pre-tuned with 12 verified zero-quality-loss 16C/32T + 64 GB + 24 GB VRAM runtime optimizations.
- **Launcher Version Display:** Shows `CBT v1.1.0` in the launcher sidebar and window title.

## [v1.0.0] — 2026-12-23

### Added
- **Full Standalone CBT Rebrand:** Unified `CBT.exe` runtime and `CBT-Launcher.exe` with custom 6-resolution icon (`launcher/cbt.ico`), Windows PE version metadata, `CBT_*` environment variables, and clean log/cache paths.
- **CBT Launcher (`CBT-Launcher.exe`):**
  - Dedicated **AMD Edition** (FSR 3/4 + Anti-Lag 2) and **NVIDIA Edition** (Streamline v2.14.16 DLSS/FG + `NV Heap 2GB` shader heap profile button).
  - Clean dark WPF UI with Console Profile, Resolution, Upscaler Quality, Frame Generation, FPS Cap, Input Mode (`Auto` / `M&K` / `Controller`), `Hide Console Window` (default ON), and automatic foreign-user config path sanitization.
  - Zero-dependency **Discord Rich Presence** over local IPC with automatic cleanup on exit.
- **Director Mode (`Cheats by choc0`):**
  - Native D3D12 overlay toggled via `F4` or `LB + RB + Y` with full input isolation and zero overhead when closed.
  - Live `.pdata`-scanned GTA VI 1.0.2.1 script native invoker.
  - **Money:** Real native GTA VI Wallet Cash (`$20,000` cap + Auto-Refill) and BuckMe Bank deposit transactions with live HUD updates.
  - **Stats & Modifiers:** `_STAT_ID_INCREMENT_FLOAT`/`INT` gain & decay rate detours, stamina drain/recharge multipliers, `0–100` attribute controls, and `Max All Player Stats` with character-record persistence.
  - **Vehicle Spawner & Weapons:** Async Leonida vehicle spawner (64-bit MurmurHash3 model keys) and 6-slot weapon loadout.
  - **Player, Wanted, World & Teleport:** God Mode, Refill Health/Armor, Never Ragdoll, Wanted Stars (`0–5` / Never Wanted), Weather, Clock, Moon Gravity, Traffic/Ped Density, Waypoint Teleport + 5 saved locations.
- **Visual & Stability Improvements:**
  - Ported `D16_S8` depth-bias scaling (`256×`) to eliminate nighttime headlight shadow ripples.
  - Ported Vodka `#4020` streamed texture recovery so signs, billboards, and props stay sharp.
  - 4-stage `DynamicGovernor` VRAM residency management.
