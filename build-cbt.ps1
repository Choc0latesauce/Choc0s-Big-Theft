<#
.SYNOPSIS
    Builds and stages Choc0's Big Theft (CBT) release bundles for Windows x64.
.PARAMETER Target
    Bundle target: 'amd', 'nvidia', 'all' (generic portable x86-64-v3), or 'local' (native CPU).
.PARAMETER Test
    Run the workspace unit tests before building the release binary.
#>
[CmdletBinding()]
param(
    [ValidateSet('all', 'amd', 'nvidia', 'local')]
    [string]$Target = 'all',
    [switch]$Test
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $RepoRoot

$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
if (-not $env:DXC) {
    $dxcCandidate = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\dxc.exe" -ErrorAction SilentlyContinue |
        Sort-Object FullName | Select-Object -Last 1
    if ($dxcCandidate) { $env:DXC = $dxcCandidate.FullName }
}

$cpuTarget = if ($Target -eq 'local') { 'native' } else { 'x86-64-v3' }
$env:RUSTFLAGS = "-C target-cpu=$cpuTarget"

$sha = (git rev-parse --short=7 HEAD 2>$null)
if (-not $sha) { $sha = 'dev' }
$env:CBT_GIT_SHA = $sha.Trim()

Write-Host "[CBT] Choc0's Big Theft build ($($env:CBT_GIT_SHA)) target=$Target cpu=$cpuTarget" -ForegroundColor Cyan

if ($Test) {
    Write-Host "[CBT] Running unit tests..." -ForegroundColor Cyan
    cargo test --locked -p larp -p larp-core -p larp-hle -p larp-gpu --lib
    if ($LASTEXITCODE -ne 0) { throw "[CBT] Unit tests failed with exit code $LASTEXITCODE" }
}

Write-Host "[CBT] Building release CBT.exe (Fat LTO + $cpuTarget)..." -ForegroundColor Cyan
cargo build --release --locked --bin CBT
if ($LASTEXITCODE -ne 0) { throw "[CBT] Release build failed with exit code $LASTEXITCODE" }

$BuiltExe = Join-Path $RepoRoot "target\release\CBT.exe"
$SdkSource = "E:\GTA_VI\CBT"
if (-not (Test-Path (Join-Path $SdkSource "D3D12"))) {
    $SdkSource = "E:\GTA_VI\MiniXS-AMD"
}

$FwDir = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319"
$CscExe = Join-Path $FwDir "csc.exe"
$WpfDir = Join-Path $FwDir "WPF"
$LauncherSrc = Join-Path $RepoRoot "launcher\Program.cs"
$LauncherIco = Join-Path $RepoRoot "launcher\cbt.ico"

function Build-CbtLauncher([string]$OutPath, [string]$Define) {
    $defineArg = if ($Define) { "/define:$Define" } else { "" }
    Write-Host "[CBT] Compiling CBT-Launcher.exe ($Define) -> $OutPath" -ForegroundColor Cyan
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
    if ($defineArg) { $cscArgs += $defineArg }
    $cscArgs += $LauncherSrc
    & $CscExe @cscArgs
    if ($LASTEXITCODE -ne 0) { throw "[CBT] CBT-Launcher.exe compilation failed with exit code $LASTEXITCODE" }
}

function Stage-VendorBundle([string]$Vendor) {
    $stageDir = Join-Path $RepoRoot "target\cbt-$Vendor-windows-x64"
    $mirrorDir = "E:\GTA_VI\CBT-$($Vendor.ToUpperInvariant())"
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

    Copy-Item -Force $BuiltExe (Join-Path $stageDir "CBT.exe")

    # Agility SDK (D3D12Core.dll + d3d12SDKLayers.dll)
    $d3dSrc = Join-Path $SdkSource "D3D12"
    if (Test-Path $d3dSrc) {
        Copy-Item -Recurse -Force $d3dSrc (Join-Path $stageDir "D3D12")
    } else {
        & (Join-Path $stageDir "CBT.exe") get-d3d12 --dir (Join-Path $stageDir "D3D12")
    }

    if ($Vendor -eq 'amd') {
        $fsrSrc = Join-Path $SdkSource "fsr"
        if (Test-Path $fsrSrc) {
            Copy-Item -Recurse -Force $fsrSrc (Join-Path $stageDir "fsr")
        } else {
            & (Join-Path $stageDir "CBT.exe") get-fsr --dir (Join-Path $stageDir "fsr")
        }
        Build-CbtLauncher (Join-Path $stageDir "CBT-Launcher.exe") "CBT_VENDOR_AMD"
        $readme = @"
Choc0's Big Theft (CBT) — Generic AMD Edition
=============================================
Portable x86-64-v3 build (works on all modern AMD Ryzen & Intel Haswell+ CPUs,
RDNA 2 / RDNA 3 / RDNA 4 GPUs with AMD FidelityFX FSR 4 / FSR 3.1 + Anti-Lag 2).

Quick Start:
1. Run CBT-Launcher.exe.
2. Open "Game & Cache Paths" and select your game_scarlett_master.exe.
3. Click LAUNCH CBT.

In-Game Controls:
- F4 or LB + RB + Y : Director Mode Cheat Menu (Cheats by choc0)
- F1 or F10     : In-Game Settings Menu
- F3            : Performance Overlay
"@
        Set-Content -Path (Join-Path $stageDir "README.txt") -Value $readme -Encoding UTF8
    }
    elseif ($Vendor -eq 'nvidia') {
        $dlssCache = Join-Path $RepoRoot "target\cbt-sdk-cache\dlss"
        if (-not (Test-Path (Join-Path $dlssCache "sl.interposer.dll"))) {
            Write-Host "[CBT] Fetching NVIDIA Streamline / DLSS SDK DLLs..." -ForegroundColor Cyan
            New-Item -ItemType Directory -Force -Path $dlssCache | Out-Null
            & (Join-Path $stageDir "CBT.exe") get-dlss --dir $dlssCache
            if ($LASTEXITCODE -ne 0) { throw "[CBT] get-dlss failed with exit code $LASTEXITCODE" }
        }
        Copy-Item -Recurse -Force $dlssCache (Join-Path $stageDir "dlss")
        Build-CbtLauncher (Join-Path $stageDir "CBT-Launcher.exe") "CBT_VENDOR_NVIDIA"
        $readme = @"
Choc0's Big Theft (CBT) — Generic NVIDIA Edition
================================================
Portable x86-64-v3 build (works on all modern Intel Haswell+ & AMD Ryzen CPUs,
NVIDIA RTX GPUs with DLSS Super Resolution + DLSS Frame Generation).

Quick Start:
1. Run CBT-Launcher.exe.
2. (Recommended once) Click "NV Heap 2GB" in the bottom bar to raise NVIDIA's
   shader heap to 2048 MiB and prevent 0x887A0005 Device Lost crashes.
3. Open "Game & Cache Paths" and select your game_scarlett_master.exe.
4. Click LAUNCH CBT.

In-Game Controls:
- F4 or LB + RB + Y : Director Mode Cheat Menu (Cheats by choc0)
- F1 or F10     : In-Game Settings Menu
- F3            : Performance Overlay
"@
        Set-Content -Path (Join-Path $stageDir "README.txt") -Value $readme -Encoding UTF8
    }

    # Mirror clean bundle to E:\GTA_VI\CBT-AMD or E:\GTA_VI\CBT-NVIDIA
    if (Test-Path $mirrorDir) {
        Remove-Item -Recurse -Force $mirrorDir
    }
    Copy-Item -Recurse -Force $stageDir $mirrorDir
    Write-Host "[CBT] Staged $Vendor bundle -> $stageDir & $mirrorDir" -ForegroundColor Green
}

if ($Target -eq 'all' -or $Target -eq 'amd') {
    Stage-VendorBundle 'amd'
}
if ($Target -eq 'all' -or $Target -eq 'nvidia') {
    Stage-VendorBundle 'nvidia'
}
if ($Target -eq 'local') {
    $StageDir = Join-Path $RepoRoot "target\cbt-windows-x64"
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
    Copy-Item -Force $BuiltExe (Join-Path $StageDir "CBT.exe")
    Build-CbtLauncher (Join-Path $StageDir "CBT-Launcher.exe") "CBT_VENDOR_AMD"
    $StandaloneDir = "E:\GTA_VI\CBT"
    New-Item -ItemType Directory -Force -Path $StandaloneDir | Out-Null
    Copy-Item -Force (Join-Path $StageDir "CBT.exe") (Join-Path $StandaloneDir "CBT.exe")
    Copy-Item -Force (Join-Path $StageDir "CBT-Launcher.exe") (Join-Path $StandaloneDir "CBT-Launcher.exe")
    Write-Host "[CBT] Staged local native build -> $StandaloneDir" -ForegroundColor Green
}
