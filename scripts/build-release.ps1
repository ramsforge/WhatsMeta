param(
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$MainManifest = Join-Path $Root "src-tauri\Cargo.toml"
$InstallerDir = Join-Path $Root "installer"
$InstallerManifest = Join-Path $InstallerDir "src-tauri\Cargo.toml"
$PayloadZip = Join-Path $InstallerDir "src-tauri\payload\whatsmeta-payload.zip"
$ReleaseOut = Join-Path $Root "release"

if ([string]::IsNullOrWhiteSpace($Version)) {
    $pkg = Get-Content (Join-Path $Root "package.json") -Raw | ConvertFrom-Json
    $Version = $pkg.version
}

Write-Host "=== WhatsMeta Release Packager (v$Version) ==="

# 1. Ensure ExifTool is staged
powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "fetch-exiftool.ps1")

# 2. Build main WhatsMeta frontend & release binary
Push-Location $Root
try {
    Write-Host "[1/5] Building WhatsMeta frontend..."
    & npm.cmd run build
    if ($LASTEXITCODE -ne 0) { throw "Main frontend build failed" }

    Write-Host "[2/5] Building WhatsMeta Rust release binary..."
    & cargo build --release --manifest-path $MainManifest --features custom-protocol
    if ($LASTEXITCODE -ne 0) { throw "Main Rust release build failed" }
} finally {
    Pop-Location
}

$MainExe = Join-Path $Root "src-tauri\target\release\whatsmeta.exe"
$ExifToolDir = Join-Path $Root "src-tauri\resources\exiftool"
if (-not (Test-Path $MainExe)) { throw "Missing $MainExe" }
if (-not (Test-Path $ExifToolDir)) { throw "Missing $ExifToolDir" }

# 3. Pack compressed payload ZIP for embedded installer
Write-Host "[3/5] Packing WhatsMeta payload archive..."
New-Item -ItemType Directory -Path (Split-Path -Parent $PayloadZip) -Force | Out-Null
$packScript = @'
import sys, zipfile
from pathlib import Path

out_zip = Path(sys.argv[1])
main_exe = Path(sys.argv[2])
exif_dir = Path(sys.argv[3])

with zipfile.ZipFile(out_zip, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    zf.write(main_exe, "whatsmeta.exe")
    for p in sorted(exif_dir.rglob("*")):
        if p.is_file():
            rel = Path("resources") / "exiftool" / p.relative_to(exif_dir)
            zf.write(p, rel.as_posix())
print(f"Packed payload: {out_zip.stat().st_size} bytes")
'@
$packScript | & python - $PayloadZip $MainExe $ExifToolDir
if ($LASTEXITCODE -ne 0) { throw "Failed packing payload zip" }

# 4. Build standalone WhatsMeta-Setup installer
Push-Location $InstallerDir
try {
    if (-not (Test-Path (Join-Path $InstallerDir "node_modules"))) {
        & npm.cmd install
        if ($LASTEXITCODE -ne 0) { throw "Installer npm install failed" }
    }
    Write-Host "[4/5] Building WhatsMeta-Setup frontend & Rust binary..."
    & npm.cmd run build
    if ($LASTEXITCODE -ne 0) { throw "Installer frontend build failed" }

    & cargo build --release --manifest-path $InstallerManifest --features custom-protocol
    if ($LASTEXITCODE -ne 0) { throw "Installer Rust release build failed" }
} finally {
    Pop-Location
}

# 5. Stage final GitHub Release artifacts & SHA256SUMS.txt
Write-Host "[5/5] Staging GitHub Release artifacts..."
New-Item -ItemType Directory -Path $ReleaseOut -Force | Out-Null

$BuiltInstaller = Join-Path $InstallerDir "src-tauri\target\release\whatsmeta-setup.exe"
if (-not (Test-Path $BuiltInstaller)) { throw "Missing $BuiltInstaller" }

$SetupGeneric = Join-Path $ReleaseOut "WhatsMeta-Setup.exe"
$SetupVersioned = Join-Path $ReleaseOut "WhatsMeta-Setup-v$Version-x64.exe"
Copy-Item -Path $BuiltInstaller -Destination $SetupGeneric -Force
Copy-Item -Path $BuiltInstaller -Destination $SetupVersioned -Force

$h1 = (Get-FileHash -Path $SetupGeneric -Algorithm SHA256).Hash.ToLowerInvariant()
$h2 = (Get-FileHash -Path $SetupVersioned -Algorithm SHA256).Hash.ToLowerInvariant()
$sumsPath = Join-Path $ReleaseOut "SHA256SUMS.txt"
Set-Content -Path $sumsPath -Value @(
    "$h1  WhatsMeta-Setup.exe",
    "$h2  WhatsMeta-Setup-v$Version-x64.exe"
) -Encoding ASCII

Write-Host ""
Write-Host "Release artifacts ready in ${ReleaseOut}:"
Write-Host "  - WhatsMeta-Setup.exe ($((Get-Item $SetupGeneric).Length) bytes)"
Write-Host "  - WhatsMeta-Setup-v$Version-x64.exe"
Write-Host "  - SHA256SUMS.txt"
Write-Host ""
Write-Host "Publish to GitHub Releases with:"
Write-Host "  gh release create v$Version `"$SetupGeneric`" `"$SetupVersioned`" `"$sumsPath`" --title `"WhatsMeta v$Version`" --notes-file CHANGELOG.md"
