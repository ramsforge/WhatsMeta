pub mod ai;
pub mod containers;
pub mod exiftool;
pub mod models;
pub mod os_meta;
pub mod pipeline;
pub mod stealth;
pub mod updater;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{AppHandle, Manager, RunEvent, State};

use crate::exiftool::ExifToolPool;
use crate::models::{
    ApplyResult, BatchRunReport, BatchScanItem, DiffPreview, EditPlan, EngineHealth,
    ImageInspectionResult, OutputOptions,
};
use crate::updater::models::{UpdateStatusSnapshot, UpdaterSettings};
use crate::updater::UpdaterManager;

pub struct AppState {
    pub exiftool: Arc<ExifToolPool>,
    pub batch_cancel: Arc<AtomicBool>,
    pub updater: Arc<UpdaterManager>,
}

#[tauri::command]
async fn check_engine_health(state: State<'_, AppState>) -> Result<EngineHealth, String> {
    let pool = Arc::clone(&state.exiftool);
    tauri::async_runtime::spawn_blocking(move || {
        let available = pool.is_available();
        let version = if available { pool.version() } else { None };
        EngineHealth {
            exiftool_available: available,
            exiftool_version: version,
            exiftool_path: pool.exe_path_str(),
            c2pa_enabled: true,
            ntfs_ads_supported: cfg!(windows),
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn expand_paths(paths: Vec<String>, recursive: bool) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || pipeline::expand_input_paths(&paths, recursive))
        .await
        .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn inspect_image(
    state: State<'_, AppState>,
    path: String,
) -> Result<ImageInspectionResult, String> {
    let pool = Arc::clone(&state.exiftool);
    tauri::async_runtime::spawn_blocking(move || pipeline::inspect_image(&pool, Path::new(&path)))
        .await
        .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
async fn inspect_batch_scan(
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<Vec<BatchScanItem>, String> {
    use rayon::prelude::*;
    let pool = Arc::clone(&state.exiftool);
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .par_iter()
            .map(|p| pipeline::batch_scan_file(&pool, Path::new(p)))
            .collect()
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn preview_diff(
    state: State<'_, AppState>,
    path: String,
    plan: EditPlan,
) -> Result<DiffPreview, String> {
    let pool = Arc::clone(&state.exiftool);
    tauri::async_runtime::spawn_blocking(move || {
        pipeline::preview_diff(&pool, Path::new(&path), &plan)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
async fn apply_changes(
    state: State<'_, AppState>,
    path: String,
    plan: EditPlan,
    output_options: OutputOptions,
) -> Result<ApplyResult, String> {
    let pool = Arc::clone(&state.exiftool);
    tauri::async_runtime::spawn_blocking(move || {
        pipeline::apply_changes(&pool, Path::new(&path), &plan, &output_options)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn run_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    plan: EditPlan,
    output_options: OutputOptions,
) -> Result<BatchRunReport, String> {
    let pool = Arc::clone(&state.exiftool);
    let cancel = Arc::clone(&state.batch_cancel);
    tauri::async_runtime::spawn_blocking(move || {
        pipeline::run_batch(Some(&app), &pool, &paths, &plan, &output_options, &cancel)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))
}

#[tauri::command]
async fn cancel_batch(state: State<'_, AppState>) -> Result<(), String> {
    state.batch_cancel.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
async fn export_audit_report(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content.as_bytes())
        .map_err(|e| format!("Failed writing report to {path}: {e}"))
}

// ==================== Updater Commands ====================

#[tauri::command]
async fn updater_get_status(state: State<'_, AppState>) -> Result<UpdateStatusSnapshot, String> {
    Ok(state.updater.snapshot())
}

#[tauri::command]
async fn updater_check_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateStatusSnapshot, String> {
    Ok(state.updater.check_updates(Some(&app)).await)
}

#[tauri::command]
async fn updater_download_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateStatusSnapshot, String> {
    let release = state
        .updater
        .snapshot()
        .available_release
        .ok_or_else(|| "No update release available to download.".to_string())?;
    Ok(state.updater.download_and_verify(Some(&app), release).await)
}

#[tauri::command]
async fn updater_cancel_download(state: State<'_, AppState>) -> Result<(), String> {
    state.updater.cancel_download();
    Ok(())
}

#[tauri::command]
async fn updater_update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: UpdaterSettings,
) -> Result<UpdateStatusSnapshot, String> {
    state.updater.update_settings(Some(&app), settings)
}

#[tauri::command]
async fn updater_restart_and_apply(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.updater.launch_staged_update(true, false)?;
    state.exiftool.shutdown_all();
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn updater_clear_staged(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.updater.clear_staged(Some(&app));
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            let pool = Arc::new(ExifToolPool::discover_and_init(Some(app.handle()), 4));
            let current_version = app.package_info().version.to_string();
            let updater = Arc::new(UpdaterManager::new(current_version));

            // Non-blocking background update check on startup if enabled
            let updater_bg = Arc::clone(&updater);
            let handle_bg = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if updater_bg.snapshot().settings.auto_check {
                    updater_bg.check_updates(Some(&handle_bg)).await;
                }
            });

            app.manage(AppState {
                exiftool: pool,
                batch_cancel: Arc::new(AtomicBool::new(false)),
                updater,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            check_engine_health,
            expand_paths,
            inspect_image,
            inspect_batch_scan,
            preview_diff,
            apply_changes,
            run_batch,
            cancel_batch,
            export_audit_report,
            updater_get_status,
            updater_check_now,
            updater_download_now,
            updater_cancel_download,
            updater_update_settings,
            updater_restart_and_apply,
            updater_clear_staged,
        ])
        .build(tauri::generate_context!())
        .expect("error while building WhatsMeta");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.exiftool.shutdown_all();
                // Apply verified staged update silently when user closes the app
                let _ = state.updater.launch_staged_update(false, true);
            }
        }
    });
}
