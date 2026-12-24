<div align="center">

<img src="assets/brand/whatsmeta-icon.svg" alt="WhatsMeta Icon" width="84" height="84" />

# WhatsMeta

> **Native Windows forensic image & AI metadata inspector, editor, and sanitizer.**  
> **100% Offline Inspection • Deep Container & Stealth AI Forensics • Built with Rust & Tauri v2**

[![GitHub Release](https://img.shields.io/github/v/release/ramsforge/WhatsMeta?style=flat-square&color=0078d4)](https://github.com/ramsforge/WhatsMeta/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-1f1f1f?style=flat-square&logo=windows)](https://github.com/ramsforge/WhatsMeta/releases/latest)
[![Built With](https://img.shields.io/badge/Built%20with-Tauri%20v2%20%2B%20Rust-d97706?style=flat-square&logo=rust)](https://tauri.app/)
[![License: MIT](https://img.shields.io/badge/License-MIT-3f3f46?style=flat-square)](LICENSE)

</div>

---

## Download & Install

Grab the latest Windows installer from the **[GitHub Releases Page](https://github.com/ramsforge/WhatsMeta/releases/latest)**:

| Package | Description | Verification |
| :--- | :--- | :--- |
| [**`WhatsMeta-Setup.exe`**](https://github.com/ramsforge/WhatsMeta/releases/latest/download/WhatsMeta-Setup.exe) | Single-window Windows x64 installer with bundled ExifTool runtime, Start Menu entry, and Apps & Features uninstaller | Verified via `SHA256SUMS.txt` |
| [**`SHA256SUMS.txt`**](https://github.com/ramsforge/WhatsMeta/releases/latest/download/SHA256SUMS.txt) | Cryptographic SHA-256 checksums for all release executables | Audited automatically by the built-in updater |

- **Zero external setup:** Installs per-user into `%LOCALAPPDATA%\Programs\WhatsMeta` with its own bundled ExifTool engine.
- **Built-in updater:** Checks `ramsforge/WhatsMeta` on startup without interrupting forensic work, verifies downloads with SHA-256 and Win32 `WinVerifyTrust`, stages verified updates cleanly, and applies them on restart or app exit while preserving user preferences.

---

## Screenshots

<div align="center">
  <img src="assets/screenshots/whatsmeta-app.png" alt="WhatsMeta Main Interface" width="840" />
  <p><em>WhatsMeta — Forensic inspection workspace with queue sidebar, live preview, metadata tables, and non-intrusive status bar updater.</em></p>
  <br />
  <img src="assets/screenshots/whatsmeta-setup.png" alt="WhatsMeta Standalone Setup Installer" width="520" />
  <p><em>WhatsMeta Setup — Custom single-window Windows installer with directory selection and rollback recovery.</em></p>
</div>

---

## Key Capabilities

### Forensic Inspection & Schema Coverage
- **All Metadata Layers:** Inspects EXIF, XMP, IPTC, MakerNotes, ICC color profiles, Photoshop 8BIM, PNG chunks (`tEXt` / `zTXt` / `iTXt`), and filesystem timestamps.
- **Binary Container & Overlay Forensics:** Hex/chunk inspector detects appended trailing EOF bytes, polyglot payloads, and Windows NTFS `Zone.Identifier` Alternate Data Streams (`ADS`).
- **AI Generation & Provenance Detection:** Dedicated decoder for **Automatic1111**, **ComfyUI** node graphs, **NovelAI**, **InvokeAI**, **Midjourney**, **C2PA Content Credentials**, and **Stealth Alpha / RGB LSB** hidden payloads.

### Precision Editing & Scrubbing
- **Selective Field Edits & Diff Review:** Modify or clear individual tags and review exact changes in the pre-save diff modal before committing to disk.
- **Batch Studio:** Drag and drop files or entire folders for multi-file inspection, cleanup, or nuclear pixel/LSB re-encoding across queues.
- **Safe Local Processing:** All analysis, hex inspection, ExifTool queries, and scrubbing run offline on your machine.

### Supported Image Formats

| Category | Formats |
| :--- | :--- |
| **Web & Standard** | `PNG`, `JPEG`, `WebP`, `GIF`, `BMP`, `SVG` |
| **Next-Gen & HDR** | `AVIF`, `HEIC`, `JXL`, `TIFF`, `EXR` |
| **Camera RAW & Creative** | `CR2`, `CR3`, `NEF`, `ARW`, `DNG`, `PSD`, `TGA`, `DDS` |

---

## Architecture Overview

```
GitHub Releases (ramsforge/WhatsMeta)
   ├── Releases JSON + ETag + Rate-Limit Policy
   ├── WhatsMeta-Setup.exe / WhatsMeta-Setup-v<ver>-x64.exe
   └── SHA256SUMS.txt
         │
         ▼  Background Check / Streaming Download
[ WhatsMeta Updater (Rust / reqwest / WinVerifyTrust) ]
   ├── Enforces SemVer anti-downgrade & prerelease channel policy
   ├── Verifies SHA-256 checksums + Windows Authenticode PE check
   └── Stages verified installer in %LOCALAPPDATA%\WhatsMeta\updates
         │
         ▼  Applies on Restart or Clean Exit (--update --pid --silent)
[ WhatsMeta Setup (whatsmeta-setup.exe) ]
   ├── Snapshots existing install & rolls back cleanly on error
   └── Extracts WhatsMeta + bundled ExifTool preserving user settings
```

---

## Repository Structure

```text
WhatsMeta/
├── assets/
│   ├── brand/                 # Monolith Dossier SVG explorations & Windows .ico assets
│   └── screenshots/           # Application & installer UI previews
├── installer/                 # Standalone frameless WhatsMeta-Setup Tauri crate
│   ├── src/                   # Dark single-window installer/updater/uninstaller UI
│   └── src-tauri/             # Embedded ZIP extractor, shortcuts, registry & rollback
├── scripts/
│   ├── build-release.ps1      # End-to-end release packager & SHA256SUMS generator
│   └── fetch-exiftool.ps1     # Stages ExifTool Windows binaries for bundling
├── src/                       # Main WhatsMeta React + TypeScript desktop UI
└── src-tauri/
    ├── src/
    │   ├── ai/                # Automatic1111, ComfyUI, NovelAI, InvokeAI, Midjourney
    │   ├── containers/        # PNG, JPEG, WebP, GIF, ISOBMFF, SVG, PSD/TGA/DDS/EXR
    │   ├── exiftool/          # Persistent -stay_open ExifTool worker pool
    │   ├── os_meta/           # Windows NTFS Alternate Data Streams (Zone.Identifier)
    │   ├── pipeline/          # Inspection orchestration, diffing & safe scrubbing
    │   ├── stealth/           # Stealth PNG Alpha & RGB LSB detector/sanitizer
    │   └── updater/           # GitHub Releases API client, SHA-256 & WinVerifyTrust
    └── tests/                 # Integration tests for forensic pipeline & updater
```

---

## Building from Source

### Prerequisites
- **Windows 10 / 11** with WebView2 Runtime
- **Rust toolchain** (`cargo`, `rustc`) & MSVC Build Tools
- **Node.js 20+** and `npm`

### 1. Install Dependencies & Stage ExifTool
```powershell
npm.cmd install
Set-Location installer; npm.cmd install; Set-Location ..
powershell -ExecutionPolicy Bypass -File .\scripts\fetch-exiftool.ps1
```

### 2. Run in Development Mode
```powershell
npm.cmd run tauri dev
```

### 3. Run Automated Tests
```powershell
npx.cmd tsc --noEmit
npm.cmd run test
cargo test --manifest-path .\src-tauri\Cargo.toml
cargo test --manifest-path .\installer\src-tauri\Cargo.toml
```

### 4. Package Standalone Installer & Release Assets
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-release.ps1
```
Outputs staged to `release/`:
- `WhatsMeta-Setup.exe`
- `WhatsMeta-Setup-v<version>-x64.exe`
- `SHA256SUMS.txt`

---

## License

This project is licensed under the **[MIT License](LICENSE)**.
