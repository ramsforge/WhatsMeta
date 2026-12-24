use std::path::Path;

use crate::models::NtfsStreamInfo;

#[cfg(windows)]
pub fn inspect_streams(path: &Path) -> Vec<NtfsStreamInfo> {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_HANDLE_EOF, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard, WIN32_FIND_STREAM_DATA,
    };

    let path_str = path.to_string_lossy();
    let mut wide: Vec<u16> = path_str.encode_utf16().collect();
    wide.push(0);

    let mut data: WIN32_FIND_STREAM_DATA = unsafe { std::mem::zeroed() };
    let mut streams = Vec::new();

    unsafe {
        let handle = FindFirstStreamW(
            wide.as_ptr(),
            FindStreamInfoStandard,
            &mut data as *mut _ as *mut std::ffi::c_void,
            0,
        );
        if handle == INVALID_HANDLE_VALUE {
            return streams;
        }

        loop {
            let len = data
                .cStreamName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cStreamName.len());
            let raw_name = String::from_utf16_lossy(&data.cStreamName[..len]);
            let byte_size = data.StreamSize.max(0) as u64;

            if raw_name != "::$DATA" && !raw_name.is_empty() {
                let clean_stream_name = raw_name
                    .strip_suffix(":$DATA")
                    .unwrap_or(&raw_name)
                    .to_string();
                let full_ads_path = format!("{}{}", path_str, clean_stream_name);
                let content = std::fs::read_to_string(&full_ads_path).ok();
                let (zone_id, referrer_url, host_url) = content
                    .as_deref()
                    .map(parse_zone_identifier)
                    .unwrap_or((None, None, None));

                streams.push(NtfsStreamInfo {
                    stream_name: clean_stream_name,
                    byte_size,
                    content_preview: content.map(|c| c.chars().take(1024).collect()),
                    zone_id,
                    referrer_url,
                    host_url,
                });
            }

            if FindNextStreamW(handle, &mut data as *mut _ as *mut std::ffi::c_void) == 0 {
                let _ = GetLastError() == ERROR_HANDLE_EOF;
                break;
            }
        }

        FindClose(handle);
    }

    streams
}

#[cfg(not(windows))]
pub fn inspect_streams(_path: &Path) -> Vec<NtfsStreamInfo> {
    Vec::new()
}

#[cfg(windows)]
pub fn strip_alternate_data_streams(path: &Path) -> Result<bool, String> {
    let streams = inspect_streams(path);
    if streams.is_empty() {
        return Ok(false);
    }
    let path_str = path.to_string_lossy();
    let mut removed_any = false;
    for s in streams {
        let full_ads = format!("{}{}", path_str, s.stream_name);
        if std::fs::remove_file(&full_ads).is_ok() {
            removed_any = true;
        }
    }
    Ok(removed_any)
}

#[cfg(not(windows))]
pub fn strip_alternate_data_streams(_path: &Path) -> Result<bool, String> {
    Ok(false)
}

fn parse_zone_identifier(text: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut zone_id = None;
    let mut referrer = None;
    let mut host = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            match k.trim() {
                "ZoneId" => zone_id = Some(v.trim().to_string()),
                "ReferrerUrl" => referrer = Some(v.trim().to_string()),
                "HostUrl" => host = Some(v.trim().to_string()),
                _ => {}
            }
        }
    }

    (zone_id, referrer, host)
}
