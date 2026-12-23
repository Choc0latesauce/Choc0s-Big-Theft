# Choc0's Big Theft (CBT) — Setup, Controls & Troubleshooting Guide

## 1. Installation

### AMD Edition (`CBT-AMD-v1.0.0-win64.zip`)
1. Extract `CBT-AMD-v1.0.0-win64.zip` to a dedicated folder (e.g., `C:\Games\CBT-AMD\`).
   - Make sure the `D3D12\` and `fsr\` folders stay right next to `CBT.exe` and `CBT-Launcher.exe`.
2. Launch **`CBT-Launcher.exe`**.
3. Under **Game & Cache Paths**, click **`...`** next to **Game Executable** and point it to your `game_scarlett_master.exe`.
4. Recommended settings for **1440p on RX 7800 XT / 16 GB GPUs**:
   - Console Profile: `Series X`
   - Output Resolution: `1440p`
   - Upscaler Quality: `quality` (or `balanced` for extra headroom)
   - Frame Generation: `2` (`fsr`) — gives smooth `60 FPS` from a locked `30 FPS` base
   - Hardware Ray Tracing: `ON`
   - Dynamic VRAM: `ON`
   - AMD Anti-Lag 2: `ON`
5. Click **`PLAY CBT`**.

### NVIDIA Edition (`CBT-NVIDIA-v1.0.0-win64.zip`)
1. Extract `CBT-NVIDIA-v1.0.0-win64.zip` to a dedicated folder (e.g., `C:\Games\CBT-NVIDIA\`).
   - Keep the `D3D12\` and `dlss\` folders next to `CBT.exe` and `CBT-Launcher.exe`.
2. Launch **`CBT-Launcher.exe`**.
3. **Important (First Time Only):** Click the **`NV Heap 2GB`** button in the launcher. This configures the NVIDIA driver's shader heap (`2048 MiB`) for `CBT.exe` and prevents `0x887A0005` device-removal crashes when entering buildings/interiors.
4. Select your `game_scarlett_master.exe` under **Game Executable**.
5. Pick your desired resolution, DLSS quality, and Frame Generation (`2×` on RTX 40-series, up to `4×` on RTX 50-series) and click **`PLAY CBT`**.

---

## 2. First Launch & Shader Cache

- On your **very first launch**, CBT compiles DirectX 12 pipelines into your **Shader Cache Dir** (`cbt-cache`). This can take a few minutes and may show a progress bar at the top of the screen — this is normal and only happens once per GPU driver version.
- Subsequent launches load cached pipelines in seconds.
- **Updating CBT:** Keep your existing `cbt-cache` folder path in the launcher so you never have to recompile shaders when upgrading.

---

## 3. Director Mode (`Cheats by choc0`)

Press **`F4`** on keyboard or **`LB + RB + Y`** on an Xbox controller to open **Director Mode**.

- **Navigation:** Arrow Keys / Numpad `8-2-4-6` / D-Pad to move; `Enter` / `Num5` / `A` to select; `Left`/`Right` to cycle selectors; `Backspace` / `Esc` / `B` to go back or close.
- **Input Isolation:** While Director Mode is open, navigation keys/buttons are isolated so you won't accidentally fire weapons, exit vehicles, or open the in-game phone.

### Money Guide (Wallet vs. BuckMe Bank)
GTA VI enforces a **$20,000 cap on carried pocket cash** per character (shops reject purchases if pocket cash is forced above $20,000). CBT's Money menu uses the game's real native transaction system for both accounts:
- **Wallet Cash (`+$5,000` / `Max Wallet $20,000` / `Auto-Refill Wallet`):** Credits the currently controlled character's pocket cash up to `$20,000`.
- **BuckMe Bank (`+$10,000` / `+$100,000` / `+$1,000,000` / `Max BuckMe Bank`):** Books a real deposit into your top-right BuckMe bank account up to your current story account limit. You can spend, withdraw, and transfer it normally.

### Stats & Modifiers
- **Stat Gain Rate (`0.25×` – `10×`):** Multiplies how quickly Strength, Muscle, Stamina, Shooting, and Grit increase.
- **Stat Loss / Decay (`0× No Decay` – `2×`):** Set to `0× (No Decay)` to completely stop stats from decaying over time.
- **Boost / Lower Attribute (`+10` / `-10`) & Max All Player Stats:** Adjusts player attributes on GTA VI's `0–100` scale and persists them to the active character record.

---

## 4. Save Files & Logs

- **Save Files:** Stored in `%LOCALAPPDATA%\cbt\data` (outside the game and launcher folders, so updating or moving CBT never deletes your saves).
- **Play Logs:** Stored in `%LOCALAPPDATA%\cbt\logs` (click **`Logs`** in the launcher to open this folder directly).

---

## 5. Troubleshooting FAQ

### Game crashes when entering buildings (NVIDIA GPUs)
- Open `CBT-Launcher.exe` and click **`NV Heap 2GB`** once (runs `CBT.exe nv-profile --mb 2048`). Restart the game.

### Mouse & Keyboard not responding (or controller conflicts)
- In `CBT-Launcher.exe`, check **Input Mode**:
  - **`Auto (Pad + M&K)`** (default): Supports both seamlessly.
  - **`Mouse & Keyboard`**: Forces M&K mode if a virtual controller/dongle is interfering.
  - **`Controller`**: Pure gamepad mode.

### Why is Frame Gen capped at 60 FPS when I pick 3× or 4× on AMD?
- AMD's FidelityFX FSR Frame Generation (`3.1.6`) only supports **2×** (1 generated frame per real frame: `30 → 60 FPS`). `3×` and `4×` Multi-Frame Generation are NVIDIA DLSS 4 (RTX 50-series) hardware features, so AMD GPUs automatically clamp to `2×`.

### Discord Rich Presence isn't showing
- Make sure Discord is running on the same Windows user session and **Display current activity as a status message** is enabled in Discord Settings → Activity Privacy.
- Make sure **Discord Rich Presence** is toggled ON in `CBT-Launcher.exe`.
