use std::fs;
use std::io::Write;

use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use whatsmeta_setup_lib::ops::{install_or_update_from_zip, parse_cli_args};

fn build_test_zip(exe_content: &[u8], omit_exe: bool) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        if !omit_exe {
            zip.start_file("whatsmeta.exe", opts).unwrap();
            zip.write_all(exe_content).unwrap();
        }
        zip.start_file("resources/exiftool/exiftool.exe", opts).unwrap();
        zip.write_all(b"EXIFTOOL_BIN").unwrap();
        zip.finish().unwrap();
    }
    buf.into_inner()
}

#[test]
fn test_cli_argument_parsing() {
    let args = vec![
        "WhatsMeta-Setup.exe".to_string(),
        "--update".to_string(),
        "--target".to_string(),
        r"C:\Apps\WhatsMeta".to_string(),
        "--pid".to_string(),
        "4242".to_string(),
        "--relaunch".to_string(),
        "--silent".to_string(),
        "--from-version".to_string(),
        "0.1.0".to_string(),
        "--to-version".to_string(),
        "0.2.0".to_string(),
    ];
    let cfg = parse_cli_args(&args, "0.1.0");
    assert_eq!(cfg.mode, "update");
    assert_eq!(cfg.target_dir.as_deref(), Some(r"C:\Apps\WhatsMeta"));
    assert_eq!(cfg.wait_pid, Some(4242));
    assert!(cfg.relaunch);
    assert!(cfg.silent);
    assert_eq!(cfg.from_version.as_deref(), Some("0.1.0"));
    assert_eq!(cfg.to_version.as_deref(), Some("0.2.0"));
}

#[test]
fn test_install_update_and_rollback_preserves_previous_version_on_failure() {
    let dir = TempDir::new().unwrap();
    let target = dir.path().join("WhatsMeta");

    // 1. Fresh install v0.1.0
    let zip_v1 = build_test_zip(b"WHATSMETA_V1", false);
    let res1 = install_or_update_from_zip(
        &zip_v1,
        &target,
        false,
        false,
        None,
        "0.1.0",
        false,
        |_| {},
    );
    assert!(res1.success, "Initial extract failed: {:?}", res1.error);
    assert_eq!(fs::read(target.join("whatsmeta.exe")).unwrap(), b"WHATSMETA_V1");
    assert_eq!(
        fs::read(target.join("resources/exiftool/exiftool.exe")).unwrap(),
        b"EXIFTOOL_BIN"
    );

    // 2. Archive missing whatsmeta.exe must fail cleanly without touching V1
    let bad_zip = build_test_zip(b"", true);
    let res_bad = install_or_update_from_zip(
        &bad_zip,
        &target,
        false,
        true,
        None,
        "0.2.0",
        false,
        |_| {},
    );
    assert!(!res_bad.success);
    assert_eq!(fs::read(target.join("whatsmeta.exe")).unwrap(), b"WHATSMETA_V1");

    // 3. Mid-extraction CRC failure AFTER overwriting whatsmeta.exe must roll back to V1
    let mut corrupt_zip = build_test_zip(b"WHATSMETA_CORRUPT_V2", false);
    let pos = corrupt_zip
        .windows(12)
        .position(|w| w == b"EXIFTOOL_BIN")
        .expect("Stored ZIP must contain EXIFTOOL_BIN bytes");
    corrupt_zip[pos] ^= 0xFF;
    let res_corrupt = install_or_update_from_zip(
        &corrupt_zip,
        &target,
        false,
        true,
        None,
        "0.2.0",
        false,
        |_| {},
    );
    assert!(!res_corrupt.success);
    assert!(res_corrupt.rolled_back, "Mid-update failure must roll back to V1");
    assert_eq!(fs::read(target.join("whatsmeta.exe")).unwrap(), b"WHATSMETA_V1");
    assert_eq!(
        fs::read(target.join("resources/exiftool/exiftool.exe")).unwrap(),
        b"EXIFTOOL_BIN"
    );

    // 4. Successful update to v0.2.0
    let zip_v2 = build_test_zip(b"WHATSMETA_V2", false);
    let res2 = install_or_update_from_zip(
        &zip_v2,
        &target,
        false,
        true,
        None,
        "0.2.0",
        false,
        |_| {},
    );
    assert!(res2.success);
    assert_eq!(fs::read(target.join("whatsmeta.exe")).unwrap(), b"WHATSMETA_V2");
}
