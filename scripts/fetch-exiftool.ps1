param(
    [string]$Version = ""
)

$ErrorActionPreference = "Stop"

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$TargetDir = Join-Path $ProjectRoot "src-tauri\resources\exiftool"
$ExeTarget = Join-Path $TargetDir "exiftool.exe"
$FilesTarget = Join-Path $TargetDir "exiftool_files"

if ((Test-Path $ExeTarget) -and (Test-Path $FilesTarget)) {
    Write-Host "ExifTool already staged at $TargetDir"
    exit 0
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    Write-Host "Checking latest ExifTool version from exiftool.org..."
    $Version = (Invoke-RestMethod -Uri "https://exiftool.org/ver.txt" -TimeoutSec 20).ToString().Trim()
}

$ArchiveName = "exiftool-$Version`_64.zip"
$PrimaryUrl = "https://exiftool.org/$ArchiveName"
$MirrorUrl = "https://sourceforge.net/projects/exiftool/files/$ArchiveName/download"

$TempZip = Join-Path $env:TEMP $ArchiveName
$TempExtract = Join-Path $env:TEMP "exiftool_extract_$Version"

if (Test-Path $TempExtract) {
    Remove-Item -Recurse -Force $TempExtract
}

Write-Host "Downloading $ArchiveName..."
try {
    Invoke-WebRequest -Uri $PrimaryUrl -OutFile $TempZip -TimeoutSec 60 -UserAgent "WhatsMeta-Builder/1.0"
} catch {
    Write-Host "Primary URL failed, trying SourceForge mirror..."
    Invoke-WebRequest -Uri $MirrorUrl -OutFile $TempZip -TimeoutSec 90 -UserAgent "WhatsMeta-Builder/1.0"
}

Write-Host "Extracting $ArchiveName..."
Expand-Archive -Path $TempZip -DestinationPath $TempExtract -Force

$ExtractedExe = Get-ChildItem -Path $TempExtract -Recurse -Filter "exiftool*.exe" | Select-Object -First 1
if (-not $ExtractedExe) {
    throw "Could not find exiftool executable inside $ArchiveName"
}

$ExtractedRoot = $ExtractedExe.DirectoryName
$ExtractedFiles = Join-Path $ExtractedRoot "exiftool_files"
if (-not (Test-Path $ExtractedFiles)) {
    throw "Could not find exiftool_files directory next to $($ExtractedExe.FullName)"
}

if (Test-Path $TargetDir) {
    Remove-Item -Recurse -Force $TargetDir
}
New-Item -ItemType Directory -Path $TargetDir -Force | Out-Null

Copy-Item -Path $ExtractedExe.FullName -Destination $ExeTarget -Force
Copy-Item -Path $ExtractedFiles -Destination $FilesTarget -Recurse -Force

Remove-Item -Force $TempZip -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $TempExtract -ErrorAction SilentlyContinue

$VerOutput = & $ExeTarget -ver
Write-Host "Staged ExifTool v$VerOutput cleanly at $TargetDir"
