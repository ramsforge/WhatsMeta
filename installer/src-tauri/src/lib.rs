pub mod ops;

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::ops::{InstallProgress, InstallResult, LaunchConfig};

struct InstallerState {
    config: Mutex<LaunchConfig>,
}

#[tauri::command]
fn get_launch_config(state: State<'_, InstallerState>) -> LaunchConfig {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
async fn start_install(
    app: AppHandle,
    target_dir: String,
    create_desktop_shortcut: bool,
    is_update: bool,
    wait_pid: Option<u32>,
    version: String,
) -> Result<InstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        ops::install_or_update(
            &PathBuf::from(&target_dir),
            create_desktop_shortcut,
            is_update,
            wait_pid,
            &version,
            |prog: InstallProgress| {
                let _ = app.emit("installer://progress", prog);
            },
        )
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
fn launch_installed_app(exe_path: String) -> Result<(), String> {
    ops::launch_exe(&PathBuf::from(&exe_path))
}

#[tauri::command]
async fn start_uninstall(target_dir: String, keep_user_data: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        ops::uninstall_app(&PathBuf::from(&target_dir), keep_user_data)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

pub fn run_with_config(config: LaunchConfig) {
    // Headless silent self-update mode (used when user exits WhatsMeta after background download)
    if config.mode == "update" && config.silent {
        let target = config
            .target_dir
            .clone()
            .unwrap_or_else(|| config.default_install_dir.clone());
        let res = ops::install_or_update(
            &PathBuf::from(&target),
            false,
            true,
            config.wait_pid,
            config.to_version.as_deref().unwrap_or(&config.version),
            |_| {},
        );
        if res.success && config.relaunch {
            let _ = ops::launch_exe(&PathBuf::from(&res.exe_path));
        }
        std::process::exit(if res.success { 0 } else { 1 });
    }

    let initial_config = config.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            app.manage(InstallerState {
                config: Mutex::new(initial_config),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_launch_config,
            start_install,
            launch_installed_app,
            start_uninstall,
        ])
        .run(tauri::generate_context!())
        .expect("error while running WhatsMeta Setup");
}
