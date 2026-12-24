# Changelog

All notable releases of **WhatsMeta** are documented here.

## v0.1.0 - Initial Public Release

### Highlights
- **Native Windows 10/11 Forensic Utility**: Dark charcoal desktop interface built with Tauri v2, Rust, React, and Tailwind CSS, featuring a seamless frameless title bar, window edge resize/snap handles, file queue sidebar, live image preview, and property inspector.
- **Comprehensive Metadata & Container Parsing**: Inspect EXIF, XMP, IPTC, MakerNotes, ICC profiles, Photoshop 8BIM, PNG chunks, binary trailing EOF data, and Windows NTFS `Zone.Identifier` Alternate Data Streams across PNG, JPEG, WebP, GIF, AVIF, HEIC, JXL, TIFF, RAW (`CR2`/`CR3`/`NEF`/`ARW`/`DNG`), PSD, TGA, DDS, BMP, SVG, and EXR.
- **AI Generation & Provenance Forensics**: Automatic detection and decoding for Automatic1111, ComfyUI workflows, NovelAI, InvokeAI, Midjourney prompts, C2PA Content Credentials, and Stealth Alpha/RGB LSB steganography.
- **Safe Editing, Diff Preview & Batch Scrubbing**: Edit or strip metadata per tag or across entire folders with side-by-side diff previews, nuclear pixel/LSB sanitization, and persistent ExifTool `-stay_open` background execution.
- **Standalone Windows Installer & Auto-Updater**: Single-window `WhatsMeta-Setup.exe` with custom target path, Start Menu & Apps registration, rollback recovery, background GitHub Releases update checks, and mandatory SHA-256 + Win32 `WinVerifyTrust` verification.
