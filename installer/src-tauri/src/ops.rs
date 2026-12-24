use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use zip::ZipArchive;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub const PAYLOAD_ZIP: &[u8] = include_bytes!("../payload/whatsmeta-payload.zip");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchConfig {
    pub mode: String, // "install" | "update" | "uninstall"
    pub version: String,
    pub default_install_dir: String,
    pub target_dir: Option<String>,
    pub wait_pid: Option<u32>,
    pub relaunch: bool,
    pub silent: bool,
    pub from_version: Option<String>,
    pub to_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallProgress {
    pub percent: f64,
    pub stage: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallResult {
    pub success: bool,
    pub install_dir: String,
    pub exe_path: String,
    pub rolled_back: bool,
    pub error: Option<String>,
}

pub fn default_install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("Programs").join("WhatsMeta")
    } else {
        PathBuf::from(r"C:\Program Files\WhatsMeta")
    }
}

pub fn parse_cli_args(args: &[String], app_version: &str) -> LaunchConfig {
    let mut mode = "install".to_string();
    let mut target_dir = None;
    let mut wait_pid = None;
    let mut relaunch = false;
    let mut silent = false;
    let mut from_version = None;
    let mut to_version = None;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--update" => mode = "update".to_string(),
            "--uninstall" => mode = "uninstall".to_string(),
            "--relaunch" => relaunch = true,
            "--silent" => silent = true,
            "--target" => {
                if i + 1 < args.len() {
                    target_dir = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--pid" => {
                if i + 1 < args.len() {
                    wait_pid = args[i + 1].parse::<u32>().ok();
                    i += 1;
                }
            }
            "--from-version" => {
                if i + 1 < args.len() {
                    from_version = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            "--to-version" => {
                if i + 1 < args.len() {
                    to_version = Some(args[i + 1].clone());
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    if mode == "uninstall" && target_dir.is_none() {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(p) = exe.parent() {
                target_dir = Some(p.to_string_lossy().to_string());
            }
        }
    }

    LaunchConfig {
        mode,
        version: app_version.to_string(),
        default_install_dir: default_install_dir().to_string_lossy().to_string(),
        target_dir,
        wait_pid,
        relaunch,
        silent,
        from_version,
        to_version,
    }
}

#[cfg(windows)]
pub fn wait_for_pid_exit(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};

    const PROCESS_SYNCHRONIZE: u32 = 0x0010_0000;

    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !handle.is_null() {
            WaitForSingleObject(handle, 20_000);
            CloseHandle(handle);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
}

#[cfg(not(windows))]
pub fn wait_for_pid_exit(_pid: u32) {}

pub fn install_or_update<F: FnMut(InstallProgress)>(
    target_dir: &Path,
    create_desktop_shortcut: bool,
    is_update: bool,
    wait_pid: Option<u32>,
    version: &str,
    on_progress: F,
) -> InstallResult {
    install_or_update_from_zip(
        PAYLOAD_ZIP,
        target_dir,
        create_desktop_shortcut,
        is_update,
        wait_pid,
        version,
        true,
        on_progress,
    )
}

pub fn install_or_update_from_zip<F: FnMut(InstallProgress)>(
    payload_zip: &[u8],
    target_dir: &Path,
    create_desktop_shortcut: bool,
    is_update: bool,
    wait_pid: Option<u32>,
    version: &str,
    register_system: bool,
    mut on_progress: F,
) -> InstallResult {
    if is_update {
        if let Some(pid) = wait_pid {
            on_progress(InstallProgress {
                percent: 4.0,
                stage: "Waiting for WhatsMeta to close...".to_string(),
                detail: format!("PID {pid}"),
            });
            wait_for_pid_exit(pid);
        }
    }

    on_progress(InstallProgress {
        percent: 8.0,
        stage: "Preparing installation directory...".to_string(),
        detail: target_dir.display().to_string(),
    });

    // Create rollback snapshot if updating an existing installation
    let rollback_dir = if is_update && target_dir.join("whatsmeta.exe").exists() {
        let rb = rollback_root_dir().join(format!("backup_{}", std::process::id()));
        if let Err(e) = create_rollback_snapshot(target_dir, &rb) {
            return InstallResult {
                success: false,
                install_dir: target_dir.display().to_string(),
                exe_path: target_dir.join("whatsmeta.exe").display().to_string(),
                rolled_back: false,
                error: Some(format!("Failed creating rollback backup: {e}")),
            };
        }
        Some(rb)
    } else {
        None
    };

    let outcome = perform_extract_and_register(
        payload_zip,
        target_dir,
        create_desktop_shortcut,
        is_update,
        version,
        register_system,
        &mut on_progress,
    );

    match outcome {
        Ok(exe_path) => {
            if let Some(rb) = rollback_dir {
                let _ = fs::remove_dir_all(rb);
            }
            on_progress(InstallProgress {
                percent: 100.0,
                stage: if is_update {
                    "Update complete".to_string()
                } else {
                    "Installation complete".to_string()
                },
                detail: exe_path.display().to_string(),
            });
            InstallResult {
                success: true,
                install_dir: target_dir.display().to_string(),
                exe_path: exe_path.display().to_string(),
                rolled_back: false,
                error: None,
            }
        }
        Err(err) => {
            let mut rolled_back = false;
            if let Some(rb) = rollback_dir {
                if restore_rollback_snapshot(&rb, target_dir).is_ok() {
                    rolled_back = true;
                }
                let _ = fs::remove_dir_all(rb);
            }
            InstallResult {
                success: false,
                install_dir: target_dir.display().to_string(),
                exe_path: target_dir.join("whatsmeta.exe").display().to_string(),
                rolled_back,
                error: Some(err),
            }
        }
    }
}

fn perform_extract_and_register<F: FnMut(InstallProgress)>(
    payload_zip: &[u8],
    target_dir: &Path,
    create_desktop_shortcut: bool,
    is_update: bool,
    version: &str,
    register_system: bool,
    on_progress: &mut F,
) -> Result<PathBuf, String> {
    fs::create_dir_all(target_dir)
        .map_err(|e| format!("Failed creating install directory {}: {e}", target_dir.display()))?;

    let mut archive = ZipArchive::new(Cursor::new(payload_zip))
        .map_err(|e| format!("Invalid embedded installer payload: {e}"))?;

    if archive.is_empty() {
        return Err(
            "Installer payload archive is empty. Build using scripts/build-release.ps1."
                .to_string(),
        );
    }

    if archive.by_name("whatsmeta.exe").is_err() {
        return Err("Invalid payload archive: missing whatsmeta.exe.".to_string());
    }

    let mut total_uncompressed: u64 = 0;
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            total_uncompressed += entry.size();
        }
    }
    total_uncompressed = total_uncompressed.max(1);

    let mut extracted_bytes: u64 = 0;
    let total_entries = archive.len();

    for i in 0..total_entries {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading archive entry {i}: {e}"))?;
        let Some(rel_path) = entry.enclosed_name() else {
            continue;
        };
        let out_path = target_dir.join(&rel_path);

        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed creating folder {}: {e}", out_path.display()))?;
            continue;
        }

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating parent folder: {e}"))?;
        }

        // Write via temp sibling on existing files to avoid partial file state
        let tmp_out = out_path.with_extension("tmp_extract");
        {
            let mut out_file = File::create(&tmp_out)
                .map_err(|e| format!("Failed writing {}: {e}", out_path.display()))?;
            let mut buf = [0u8; 64 * 1024];
            loop {
                let n = entry
                    .read(&mut buf)
                    .map_err(|e| format!("Failed reading compressed entry: {e}"))?;
                if n == 0 {
                    break;
                }
                out_file
                    .write_all(&buf[..n])
                    .map_err(|e| format!("Failed writing extracted bytes: {e}"))?;
                extracted_bytes += n as u64;
            }
            out_file
                .flush()
                .map_err(|e| format!("Failed flushing file {}: {e}", out_path.display()))?;
        }

        if out_path.exists() {
            fs::remove_file(&out_path)
                .map_err(|e| format!("Cannot replace {}: {e} (is WhatsMeta still running?)", out_path.display()))?;
        }
        fs::rename(&tmp_out, &out_path)
            .map_err(|e| format!("Failed finalizing {}: {e}", out_path.display()))?;

        let pct = 10.0 + ((extracted_bytes as f64 / total_uncompressed as f64) * 78.0).min(78.0);
        if i % 8 == 0 || rel_path.to_string_lossy().ends_with(".exe") || i + 1 == total_entries {
            on_progress(InstallProgress {
                percent: pct,
                stage: format!("Extracting files ({}/{})", i + 1, total_entries),
                detail: rel_path.display().to_string(),
            });
        }
    }

    let exe_path = target_dir.join("whatsmeta.exe");
    if !exe_path.exists() {
        return Err("Extracted payload is missing whatsmeta.exe".to_string());
    }

    // Copy self as uninstaller inside target_dir
    on_progress(InstallProgress {
        percent: 91.0,
        stage: "Registering uninstaller & shortcuts...".to_string(),
        detail: "WhatsMeta-Uninstall.exe".to_string(),
    });
    if register_system {
        let uninstaller_path = target_dir.join("WhatsMeta-Uninstall.exe");
        if let Ok(cur_exe) = std::env::current_exe() {
            if cur_exe.to_string_lossy().to_ascii_lowercase()
                != uninstaller_path.to_string_lossy().to_ascii_lowercase()
            {
                let _ = fs::copy(&cur_exe, &uninstaller_path);
            }
        }

        // Create Start Menu shortcut (always) & Desktop shortcut (if chosen)
        create_windows_shortcuts(&exe_path, target_dir, create_desktop_shortcut, is_update)?;

        // Register Windows Apps & Features Uninstall entry
        register_uninstall_entry(target_dir, &exe_path, &uninstaller_path, version, total_uncompressed)?;
    }

    on_progress(InstallProgress {
        percent: 97.0,
        stage: "Finalizing installation...".to_string(),
        detail: "Ready".to_string(),
    });

    Ok(exe_path)
}

fn create_rollback_snapshot(target_dir: &Path, rb_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(rb_dir).map_err(|e| format!("{e}"))?;
    let exe = target_dir.join("whatsmeta.exe");
    if exe.exists() {
        fs::copy(&exe, rb_dir.join("whatsmeta.exe")).map_err(|e| format!("{e}"))?;
    }
    let res = target_dir.join("resources");
    if res.exists() {
        copy_dir_recursive(&res, &rb_dir.join("resources"))?;
    }
    Ok(())
}

fn restore_rollback_snapshot(rb_dir: &Path, target_dir: &Path) -> Result<(), String> {
    let rb_exe = rb_dir.join("whatsmeta.exe");
    if rb_exe.exists() {
        let dest_exe = target_dir.join("whatsmeta.exe");
        let _ = fs::remove_file(&dest_exe);
        fs::copy(&rb_exe, &dest_exe).map_err(|e| format!("{e}"))?;
    }
    let rb_res = rb_dir.join("resources");
    if rb_res.exists() {
        let dest_res = target_dir.join("resources");
        let _ = fs::remove_dir_all(&dest_res);
        copy_dir_recursive(&rb_res, &dest_res)?;
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("{e}"))?;
    for entry in fs::read_dir(src).map_err(|e| format!("{e}"))? {
        let entry = entry.map_err(|e| format!("{e}"))?;
        let ty = entry.file_type().map_err(|e| format!("{e}"))?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), &to).map_err(|e| format!("{e}"))?;
        }
    }
    Ok(())
}

fn rollback_root_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("WhatsMeta").join("rollback")
    } else {
        std::env::temp_dir().join("WhatsMeta").join("rollback")
    }
}

#[cfg(windows)]
fn create_windows_shortcuts(
    exe_path: &Path,
    target_dir: &Path,
    create_desktop: bool,
    is_update: bool,
) -> Result<(), String> {
    use mslnk::ShellLink;

    let exe_str = exe_path.to_string_lossy().to_string();
    let dir_str = target_dir.to_string_lossy().to_string();

    if let Ok(appdata) = std::env::var("APPDATA") {
        let start_dir = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        let _ = fs::create_dir_all(&start_dir);
        let lnk_path = start_dir.join("WhatsMeta.lnk");
        let mut sl = ShellLink::new(&exe_str).map_err(|e| format!("Shortcut error: {e}"))?;
        sl.set_working_dir(Some(dir_str.clone()));
        sl.set_icon_location(Some(exe_str.clone()));
        sl.create_lnk(&lnk_path)
            .map_err(|e| format!("Failed creating Start Menu shortcut: {e}"))?;
    }

    if create_desktop && !is_update {
        if let Ok(user_profile) = std::env::var("USERPROFILE") {
            let desktop_lnk = PathBuf::from(user_profile).join("Desktop").join("WhatsMeta.lnk");
            let mut sl = ShellLink::new(&exe_str).map_err(|e| format!("Shortcut error: {e}"))?;
            sl.set_working_dir(Some(dir_str));
            sl.set_icon_location(Some(exe_str));
            sl.create_lnk(&desktop_lnk)
                .map_err(|e| format!("Failed creating Desktop shortcut: {e}"))?;
        }
    }

    Ok(())
}

#[cfg(not(windows))]
fn create_windows_shortcuts(
    _exe_path: &Path,
    _target_dir: &Path,
    _create_desktop: bool,
    _is_update: bool,
) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn register_uninstall_entry(
    target_dir: &Path,
    exe_path: &Path,
    uninstaller_path: &Path,
    version: &str,
    size_bytes: u64,
) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WhatsMeta")
        .map_err(|e| format!("Failed registering uninstall key: {e}"))?;

    let _ = key.set_value("DisplayName", &"WhatsMeta");
    let _ = key.set_value("DisplayVersion", &version);
    let _ = key.set_value("Publisher", &"WhatsMeta");
    let _ = key.set_value("DisplayIcon", &format!("{},0", exe_path.display()));
    let _ = key.set_value("InstallLocation", &target_dir.to_string_lossy().to_string());
    let _ = key.set_value(
        "UninstallString",
        &format!("\"{}\" --uninstall", uninstaller_path.display()),
    );
    let _ = key.set_value("NoModify", &1u32);
    let _ = key.set_value("NoRepair", &1u32);
    let _ = key.set_value("EstimatedSize", &((size_bytes / 1024).max(1) as u32));

    Ok(())
}

#[cfg(not(windows))]
fn register_uninstall_entry(
    _target_dir: &Path,
    _exe_path: &Path,
    _uninstaller_path: &Path,
    _version: &str,
    _size_bytes: u64,
) -> Result<(), String> {
    Ok(())
}

pub fn uninstall_app(target_dir: &Path, keep_user_data: bool) -> Result<(), String> {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let start_lnk = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("WhatsMeta.lnk");
        let _ = fs::remove_file(start_lnk);
    }

    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let desktop_lnk = PathBuf::from(user_profile).join("Desktop").join("WhatsMeta.lnk");
        let _ = fs::remove_file(desktop_lnk);
    }

    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let _ = hkcu.delete_subkey_all(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\WhatsMeta");
    }

    let _ = fs::remove_file(target_dir.join("whatsmeta.exe"));
    let _ = fs::remove_dir_all(target_dir.join("resources"));

    if !keep_user_data {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let _ = fs::remove_dir_all(PathBuf::from(local).join("WhatsMeta"));
        }
    }

    // Schedule clean removal of WhatsMeta-Uninstall.exe and empty install directory after exit
    #[cfg(windows)]
    {
        let uninst = target_dir.join("WhatsMeta-Uninstall.exe");
        let cmd_line = format!(
            "ping 127.0.0.1 -n 3 > nul & del /f /q \"{}\" & rd /q \"{}\"",
            uninst.display(),
            target_dir.display()
        );
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/C", &cmd_line]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        let _ = cmd.spawn();
    }

    Ok(())
}

pub fn launch_exe(exe_path: &Path) -> Result<(), String> {
    Command::new(exe_path)
        .spawn()
        .map_err(|e| format!("Failed launching {}: {e}", exe_path.display()))?;
    Ok(())
}
