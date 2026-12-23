# Changelog

All notable changes to **Choc0's Big Theft (CBT)** are documented here.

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
