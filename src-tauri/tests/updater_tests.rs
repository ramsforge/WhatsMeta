use std::fs;
use std::path::Path;

use tempfile::TempDir;

use whatsmeta_lib::updater::github::{is_newer_version, parse_semver_tag, select_release_assets};
use whatsmeta_lib::updater::models::{ReleaseAssetInfo, SignatureStatus};
use whatsmeta_lib::updater::verify::{
    compute_file_sha256, parse_sha256sums, verify_downloaded_installer,
    verify_windows_authenticode,
};

#[test]
fn test_semver_comparison_never_downgrades() {
    assert_eq!(parse_semver_tag("v0.2.0").unwrap().to_string(), "0.2.0");
    assert_eq!(parse_semver_tag("V1.3.4-beta.1").unwrap().to_string(), "1.3.4-beta.1");
    assert!(parse_semver_tag("not-a-version").is_none());

    assert!(is_newer_version("0.1.0", "v0.2.0"));
    assert!(is_newer_version("0.1.0", "0.1.1"));
    assert!(!is_newer_version("0.2.0", "v0.2.0"));
    assert!(!is_newer_version("0.2.0", "v0.1.9"));
    // Prerelease is lower precedence than stable 0.2.0
    assert!(!is_newer_version("0.2.0", "v0.2.0-rc.1"));
    assert!(is_newer_version("0.2.0-rc.1", "v0.2.0"));
}

#[test]
fn test_github_asset_selection_and_checksum_parsing() {
    let assets = vec![
        ReleaseAssetInfo {
            name: "WhatsMeta-Uninstall.exe".to_string(),
            download_url: "https://example.com/uninst.exe".to_string(),
            size: 100,
            api_digest_sha256: None,
        },
        ReleaseAssetInfo {
            name: "WhatsMeta-Setup-v0.2.0-x64.exe".to_string(),
            download_url: "https://example.com/setup.exe".to_string(),
            size: 15_000_000,
            api_digest_sha256: None,
        },
        ReleaseAssetInfo {
            name: "SHA256SUMS.txt".to_string(),
            download_url: "https://example.com/SHA256SUMS.txt".to_string(),
            size: 128,
            api_digest_sha256: None,
        },
    ];

    let (inst, cs) = select_release_assets(&assets);
    assert_eq!(inst.unwrap().name, "WhatsMeta-Setup-v0.2.0-x64.exe");
    assert_eq!(cs.unwrap().name, "SHA256SUMS.txt");

    let sums = "\
# Release checksums
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  WhatsMeta-Setup.exe
fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210 *WhatsMeta-Setup-v0.2.0-x64.exe
";
    assert_eq!(
        parse_sha256sums(sums, "WhatsMeta-Setup-v0.2.0-x64.exe").as_deref(),
        Some("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
    );
    assert!(parse_sha256sums(sums, "missing.exe").is_none());
}

#[test]
fn test_installer_hash_and_authenticode_verification() {
    let dir = TempDir::new().unwrap();

    // 1. Copy our real compiled unsigned Windows PE executable to test genuine Authenticode + SHA-256 checks
    let self_exe = std::env::current_exe().unwrap();
    let pe_copy = dir.path().join("WhatsMeta-Setup.exe");
    fs::copy(&self_exe, &pe_copy).unwrap();

    let real_hash = compute_file_sha256(&pe_copy).unwrap();
    assert_eq!(real_hash.len(), 64);

    // Matching hash + require_signed=false passes with Unsigned status
    let (actual, sig) = verify_downloaded_installer(&pe_copy, &real_hash, false).unwrap();
    assert_eq!(actual, real_hash);
    assert_eq!(sig, SignatureStatus::Unsigned);

    // Matching hash + require_signed=true blocks unsigned PE binary
    assert!(verify_downloaded_installer(&pe_copy, &real_hash, true).is_err());

    // Mismatched hash MUST reject binary
    let bad_hash = "0".repeat(64);
    assert!(verify_downloaded_installer(&pe_copy, &bad_hash, false).is_err());

    // 2. Non-PE payload must be rejected even if SHA-256 matches
    let fake_exe = dir.path().join("Fake.exe");
    fs::write(&fake_exe, b"NOT_A_PE_BINARY").unwrap();
    let fake_hash = compute_file_sha256(&fake_exe).unwrap();
    assert!(verify_downloaded_installer(&fake_exe, &fake_hash, false).is_err());

    // 3. Verify genuine embedded Authenticode check on signed Windows tool binary if present
    #[cfg(windows)]
    {
        for candidate in [
            r"C:\Program Files\nodejs\node.exe",
            r"C:\Program Files\Git\cmd\git.exe",
        ] {
            let p = Path::new(candidate);
            if p.exists() {
                assert_eq!(
                    verify_windows_authenticode(p),
                    SignatureStatus::Trusted,
                    "Expected trusted signature on {candidate}"
                );
                break;
            }
        }
    }
}
