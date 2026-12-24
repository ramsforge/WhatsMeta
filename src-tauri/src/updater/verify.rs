use std::fs::File;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::updater::models::SignatureStatus;

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|e| format!("Failed opening file for hashing: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Failed reading file for hashing: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn parse_sha256sums(text: &str, target_filename: &str) -> Option<String> {
    let target_lower = target_filename.to_ascii_lowercase();
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    for line in &lines {
        // Format: "<64-hex>  <filename>" or "<64-hex> *<filename>"
        let mut parts = line.splitn(2, char::is_whitespace);
        let hash_part = parts.next()?.trim();
        if hash_part.len() == 64 && hash_part.chars().all(|c| c.is_ascii_hexdigit()) {
            if let Some(rest) = parts.next() {
                let fname = rest.trim().trim_start_matches('*').trim_start_matches("./");
                let base = Path::new(fname)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(fname)
                    .to_ascii_lowercase();
                if base == target_lower {
                    return Some(hash_part.to_ascii_lowercase());
                }
            } else if lines.len() == 1 {
                // Single bare hash file (e.g. WhatsMeta-Setup.exe.sha256)
                return Some(hash_part.to_ascii_lowercase());
            }
        }
    }
    None
}

#[cfg(windows)]
pub fn verify_windows_authenticode(path: &Path) -> SignatureStatus {
    use std::mem;
    use std::ptr;
    use windows_sys::Win32::Security::WinTrust::{
        WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_FILE_INFO,
        WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY,
        WTD_UI_NONE,
    };

    const TRUST_E_NOSIGNATURE: i32 = 0x800B0100u32 as i32;
    const TRUST_E_SUBJECT_FORM_UNKNOWN: i32 = 0x800B0003u32 as i32;
    const TRUST_E_SUBJECT_NOT_TRUSTED: i32 = 0x800B0004u32 as i32;
    const TRUST_E_BAD_DIGEST: i32 = 0x80096010u32 as i32;
    const TRUST_E_EXPLICIT_DISTRUST: i32 = 0x800B0111u32 as i32;

    let mut wide_path: Vec<u16> = path.to_string_lossy().encode_utf16().collect();
    wide_path.push(0);

    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide_path.as_ptr(),
        hFile: ptr::null_mut(),
        pgKnownSubject: ptr::null_mut(),
    };

    let mut data: WINTRUST_DATA = unsafe { mem::zeroed() };
    data.cbStruct = mem::size_of::<WINTRUST_DATA>() as u32;
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwUnionChoice = WTD_CHOICE_FILE;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    data.Anonymous.pFile = &mut file_info;

    let mut action_id = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let status = unsafe {
        let s = WinVerifyTrust(
            ptr::null_mut(),
            &mut action_id,
            &mut data as *mut _ as *mut std::ffi::c_void,
        );
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(
            ptr::null_mut(),
            &mut action_id,
            &mut data as *mut _ as *mut std::ffi::c_void,
        );
        s
    };

    match status {
        0 => SignatureStatus::Trusted,
        TRUST_E_NOSIGNATURE => SignatureStatus::Unsigned,
        TRUST_E_SUBJECT_FORM_UNKNOWN => SignatureStatus::InvalidOrUntrusted {
            code: format!("{status:#010X}"),
            message: "Downloaded file is not a valid Windows PE executable.".to_string(),
        },
        TRUST_E_BAD_DIGEST => SignatureStatus::InvalidOrUntrusted {
            code: format!("{status:#010X}"),
            message: "Installer digital signature digest is invalid (file may be tampered).".to_string(),
        },
        TRUST_E_EXPLICIT_DISTRUST | TRUST_E_SUBJECT_NOT_TRUSTED => {
            SignatureStatus::InvalidOrUntrusted {
                code: format!("{status:#010X}"),
                message: "Installer digital signature is explicitly untrusted.".to_string(),
            }
        }
        other => SignatureStatus::InvalidOrUntrusted {
            code: format!("{other:#010X}"),
            message: format!("Authenticode verification returned code {other:#010X}."),
        },
    }
}

#[cfg(not(windows))]
pub fn verify_windows_authenticode(_path: &Path) -> SignatureStatus {
    SignatureStatus::Unsigned
}

pub fn verify_downloaded_installer(
    path: &Path,
    expected_sha256: &str,
    require_signed: bool,
) -> Result<(String, SignatureStatus), String> {
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Refusing to verify installer: invalid SHA-256 expectation.".to_string());
    }

    let actual = compute_file_sha256(path)?;
    if actual != expected {
        return Err(format!(
            "SHA-256 checksum mismatch (expected {expected}, got {actual}). Downloaded installer rejected."
        ));
    }

    let sig = verify_windows_authenticode(path);
    match &sig {
        SignatureStatus::Trusted => Ok((actual, sig)),
        SignatureStatus::Unsigned => {
            if require_signed {
                Err("Security policy requires a trusted Authenticode signature, but this installer is unsigned.".to_string())
            } else {
                Ok((actual, sig))
            }
        }
        SignatureStatus::InvalidOrUntrusted { message, .. } => Err(message.clone()),
    }
}
