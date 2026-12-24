<#
.SYNOPSIS
    Builds and stages the custom Choc0's Big Theft (CBT) 7950X + RTX 4090 Edition bundle.
.DESCRIPTION
    Compiles CBT.exe with Zen 4 (-C target-cpu=znver4) + Fat LTO + codegen-units=1
    in an isolated cargo target directory (target-7950x-4090), compiles CBT-Launcher.exe
    with CBT_VENDOR_NVIDIA_4090 (injecting verified 7950X/64GB/4090 zero-quality-loss
    runtime tuning), and stages a clean portable bundle to E:\GTA_VI\CBT-7950X-4090\.
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $RepoRoot

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
if (-not $env:DXC) {
    $dxcCandidate = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\dxc.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName | Select-Object -Last 1
    if ($dxcCandidate) { $env:DXC = $dxcCandidate.FullName }
}

# Isolated target directory so this build never contends with default target/
$TargetDir = Join-Path $RepoRoot "target-7950x-4090"
$env:CARGO_TARGET_DIR = $TargetDir

# Target AMD Ryzen 9 7950X (Zen 4: AVX-512, AVX2, FMA, VPCLMULQDQ, Zen 4 scheduling)
# Combined with [profile.release] lto = "fat" and codegen-units = 1 in Cargo.toml.
# Use --target + CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS (and clear global RUSTFLAGS)
# so host build scripts run natively on any build PC (even non-AVX-512 CPUs) while CBT.exe
# and all target crates are compiled with full Zen 4 / AVX-512 codegen!
Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = "-C target-cpu=znver4"

$sha = (git rev-parse --short=7 HEAD 2>$null)
if (-not $sha) { $sha = 'dev' }
$env:CBT_GIT_SHA = $sha.Trim()

Write-Host "[CBT 7950X+4090] Building release CBT.exe ($($env:CBT_GIT_SHA)) cpu=znver4 targetDir=$TargetDir..." -ForegroundColor Cyan
cargo build --release --locked --target x86_64-pc-windows-msvc --bin CBT
if ($LASTEXITCODE -ne 0) { throw "[CBT 7950X+4090] Release build failed with exit code $LASTEXITCODE" }

$BuiltExe = Join-Path $TargetDir "x86_64-pc-windows-msvc\release\CBT.exe"
if (-not (Test-Path $BuiltExe)) { throw "[CBT 7950X+4090] Built CBT.exe not found at $BuiltExe" }

$FwDir = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319"
$CscExe = Join-Path $FwDir "csc.exe"
$WpfDir = Join-Path $FwDir "WPF"
$LauncherSrc = Join-Path $RepoRoot "launcher\Program.cs"
$LauncherIco = Join-Path $RepoRoot "launcher\cbt.ico"

function Build-CbtLauncher([string]$OutPath, [string]$Define) {
    Write-Host "[CBT 7950X+4090] Compiling CBT-Launcher.exe ($Define) -> $OutPath" -ForegroundColor Cyan
    $cscArgs = @(
        "/nologo", "/target:winexe", "/optimize+", "/platform:x64",
        "/out:$OutPath",
        "/r:$WpfDir\PresentationCore.dll",
        "/r:$WpfDir\PresentationFramework.dll",
        "/r:$WpfDir\WindowsBase.dll",
        "/r:$FwDir\System.Xaml.dll",
        "/r:$FwDir\System.Runtime.Serialization.dll"
    )
    if (Test-Path $LauncherIco) { $cscArgs += "/win32icon:$LauncherIco" }
    if ($Define) { $cscArgs += "/define:$Define" }
    $cscArgs += $LauncherSrc
    & $CscExe @cscArgs
    if ($LASTEXITCODE -ne 0) { throw "[CBT 7950X+4090] CBT-Launcher.exe compilation failed with exit code $LASTEXITCODE" }
}

$StageDir = Join-Path $TargetDir "cbt-7950x-4090-windows-x64"
$MirrorDir = "E:\GTA_VI\CBT-7950X-4090"

if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

# 1. Core CBT.exe (Zen 4 + Fat LTO + codegen-units=1)
Copy-Item -Force $BuiltExe (Join-Path $StageDir "CBT.exe")

# 2. Tailored CBT-Launcher.exe (CBT_VENDOR_NVIDIA_4090)
Build-CbtLauncher (Join-Path $StageDir "CBT-Launcher.exe") "CBT_VENDOR_NVIDIA_4090"

# 3. DirectX 12 Agility SDK (D3D12Core.dll + d3d12SDKLayers.dll) — copy files only (no nested duplicate dirs)
$d3dDest = Join-Path $StageDir "D3D12"
New-Item -ItemType Directory -Force -Path $d3dDest | Out-Null
$d3dCandidates = @(
    "E:\GTA_VI\CBT-NVIDIA\D3D12",
    "E:\GTA_VI\CBT\D3D12",
    "E:\GTA_VI\MiniXS-AMD\D3D12"
)
$d3dSrc = $d3dCandidates | Where-Object { Test-Path (Join-Path $_ "D3D12Core.dll") } | Select-Object -First 1
if ($d3dSrc) {
    Get-ChildItem -File $d3dSrc | Copy-Item -Force -Destination $d3dDest
} else {
    & (Join-Path $StageDir "CBT.exe") get-d3d12 --dir $d3dDest
    if ($LASTEXITCODE -ne 0) { throw "[CBT 7950X+4090] get-d3d12 failed with exit code $LASTEXITCODE" }
}

# 4. NVIDIA DLSS 3.5 + Streamline / Reflex DLLs — copy files only (no nested duplicate dirs)
$dlssDest = Join-Path $StageDir "dlss"
New-Item -ItemType Directory -Force -Path $dlssDest | Out-Null
$dlssCandidates = @(
    "E:\GTA_VI\CBT-NVIDIA\dlss",
    (Join-Path $RepoRoot "target\cbt-sdk-cache\dlss")
)
$dlssSrc = $dlssCandidates | Where-Object { Test-Path (Join-Path $_ "nvngx_dlss.dll") } | Select-Object -First 1
if ($dlssSrc) {
    Get-ChildItem -File $dlssSrc | Copy-Item -Force -Destination $dlssDest
} else {
    Write-Host "[CBT 7950X+4090] Fetching NVIDIA DLSS / Streamline DLLs..." -ForegroundColor Cyan
    & (Join-Path $StageDir "CBT.exe") get-dlss --dir $dlssDest
    if ($LASTEXITCODE -ne 0) { throw "[CBT 7950X+4090] get-dlss failed with exit code $LASTEXITCODE" }
}

# 5. License & Third-Party Notices
$licenseSrc = Join-Path $RepoRoot "LICENSE"
if (Test-Path $licenseSrc) {
    Copy-Item -Force $licenseSrc (Join-Path $StageDir "LICENSE.txt")
}
$noticeSrc = Join-Path $RepoRoot "NOTICE"
if (Test-Path $noticeSrc) {
    Copy-Item -Force $noticeSrc (Join-Path $StageDir "NOTICE.txt")
}

# 6. Tailored README.txt
$readme = @"
Choc0's Big Theft (CBT) — 7950X + RTX 4090 Custom Edition
=========================================================
Maximum-performance, zero-quality-loss edition compiled specifically for:
- CPU : AMD Ryzen 9 7950X (Zen 4 / znver4 + AVX-512 + Fat LTO, 16C / 32T)
- RAM : 64 GB DDR5
- GPU : NVIDIA GeForce RTX 4090 (24 GB VRAM, Ada Lovelace, DLSS 3.5 + FG 2x, Reflex Boost, Hardware RT)
- OS  : Windows 11 Pro 24H2

1-Step Quick Start:
1. Run CBT-Launcher.exe.
2. (One-time setup) Click "NV Heap 2GB" in the bottom bar (Admin prompt) to raise
   NVIDIA's shader heap to 2048 MiB and prevent 0x887A0005 Device Lost crashes.
3. Open "Game & Cache Paths" and select your game_scarlett_master.exe.
4. Click LAUNCH CBT. (Tip: 1440p + DLSS Quality + FG 2x is default; 4K is also ready in the dropdown!)

What's Tuned Behind the Scenes (Zero Visual Quality Loss):
- Native Zen 4 (znver4 + AVX-512) + Fat LTO + codegen-units=1 binary
- DirectStorage: 12 decompression workers + 256 MiB staging buffer (fast city streaming)
- Pipeline Warmup: 16 background compile workers (THREAD_PRIORITY_LOWEST in-world)
- 24 GB VRAM Full-Quality Mode: Uncapped Series X stream budget, 2048 MiB kept-mip cache,
  Dynamic VRAM throttling off by default, dedicated alias-pool copies
- 64 GB RAM Smoothness: 256 KiB command-list container reuse + NVIDIA DXCache kept hot in RAM
- Latency & Pacing: NVIDIA Reflex On + Boost, 50 us tight wait-spin for smoother 1% lows,
  6 Opus audio decode workers + 4 DSP convolution workers

In-Game Controls:
- F4 or LB + RB + Y : Director Mode Cheat Menu (Cheats by choc0)
- F1 or F10         : In-Game Settings Menu
- F3                : Performance Overlay
"@
Set-Content -Path (Join-Path $StageDir "README.txt") -Value $readme -Encoding UTF8

# 7. Mirror clean bundle to E:\GTA_VI\CBT-7950X-4090\
if (Test-Path $MirrorDir) {
    Remove-Item -Recurse -Force $MirrorDir
}
Copy-Item -Recurse -Force $StageDir $MirrorDir

Write-Host "[CBT 7950X+4090] Staged clean portable bundle -> $MirrorDir" -ForegroundColor Green
Get-ChildItem $MirrorDir | Select-Object Name, Length, Mode | Format-Table -AutoSize
