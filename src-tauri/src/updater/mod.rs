pub mod github;
pub mod models;
pub mod verify;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use futures_util::StreamExt;
use reqwest::header::USER_AGENT;
use reqwest::Client;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

use crate::updater::github::{fetch_latest_release, is_newer_version, parse_semver_tag};
use crate::updater::models::{
    DownloadProgress, ReleaseInfo, StagedUpdate, UpdateStatusSnapshot, UpdaterPhase,
    UpdaterSettings,
};
use crate::updater::verify::{parse_sha256sums, verify_downloaded_installer};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct UpdaterManager {
    pub current_version: String,
    pub client: Client,
    pub state: Mutex<UpdateStatusSnapshot>,
    pub cancel_download: Arc<AtomicBool>,
    pub apply_on_exit_guard: AtomicBool,
}

impl UpdaterManager {
    pub fn new(current_version: String) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| Client::new());

        let settings = load_settings();
        let mut staged = load_staged_update();

        // Clean up staged/rollback remnants if current version already caught up or passed
        if let Some(ref st) = staged {
            if !is_newer_version(&current_version, &st.tag_name) {
                let _ = fs::remove_file(staged_manifest_path());
                cleanup_old_update_dirs();
                staged = None;
            }
        }

        let initial_phase = if staged.is_some() {
            UpdaterPhase::ReadyToInstall
        } else {
            UpdaterPhase::Idle
        };

        let snapshot = UpdateStatusSnapshot {
            current_version: current_version.clone(),
            phase: initial_phase,
            available_release: settings
                .cached_release
                .clone()
                .filter(|r| is_newer_version(&current_version, &r.tag_name)),
            staged_update: staged,
            progress: None,
            last_error: None,
            rate_limit_reset_utc: None,
            settings,
        };

        Self {
            current_version,
            client,
            state: Mutex::new(snapshot),
            cancel_download: Arc::new(AtomicBool::new(false)),
            apply_on_exit_guard: AtomicBool::new(false),
        }
    }

    pub fn snapshot(&self) -> UpdateStatusSnapshot {
        self.state.lock().unwrap().clone()
    }

    fn emit_snapshot(&self, app: Option<&AppHandle>) {
        if let Some(handle) = app {
            let snap = self.snapshot();
            let _ = handle.emit("updater://state", snap);
        }
    }

    pub fn update_settings(
        &self,
        app: Option<&AppHandle>,
        mut new_settings: UpdaterSettings,
    ) -> Result<UpdateStatusSnapshot, String> {
        let repo = new_settings.github_repo.trim().trim_matches('/').to_string();
        if !repo.contains('/') || repo.split('/').count() != 2 {
            return Err("GitHub repository must be formatted as 'owner/repo'.".to_string());
        }
        let repo_changed = {
            let guard = self.state.lock().unwrap();
            guard.settings.github_repo != repo
                || guard.settings.include_prereleases != new_settings.include_prereleases
        };
        new_settings.github_repo = repo;
        if repo_changed {
            new_settings.etag = None;
            new_settings.cached_release = None;
        }
        save_settings(&new_settings)?;

        let snap = {
            let mut guard = self.state.lock().unwrap();
            guard.settings = new_settings;
            if repo_changed {
                guard.available_release = None;
                guard.phase = UpdaterPhase::Idle;
                guard.last_error = None;
            }
            guard.clone()
        };
        self.emit_snapshot(app);
        Ok(snap)
    }

    pub async fn check_updates(&self, app: Option<&AppHandle>) -> UpdateStatusSnapshot {
        let settings = {
            let mut guard = self.state.lock().unwrap();
            guard.phase = UpdaterPhase::Checking;
            guard.last_error = None;
            guard.settings.clone()
        };
        self.emit_snapshot(app);

        let res = fetch_latest_release(&self.client, &self.current_version, &settings).await;

        let mut should_bg_download: Option<ReleaseInfo> = None;

        {
            let mut guard = self.state.lock().unwrap();
            match res {
                Ok(outcome) => {
                    guard.rate_limit_reset_utc = outcome.rate_limit_reset_utc;
                    guard.settings.etag = outcome.new_etag;
                    guard.settings.last_checked_utc = Some(Utc::now().to_rfc3339());
                    guard.settings.cached_release = outcome.latest_release.clone();
                    let _ = save_settings(&guard.settings);

                    if let Some(ref rel) = outcome.latest_release {
                        if is_newer_version(&self.current_version, &rel.tag_name) {
                            guard.available_release = Some(rel.clone());
                            // Keep ReadyToInstall if same version is already staged & verified
                            let already_staged = guard
                                .staged_update
                                .as_ref()
                                .map(|s| s.version == rel.version && Path::new(&s.installer_path).exists())
                                .unwrap_or(false);

                            if already_staged {
                                guard.phase = UpdaterPhase::ReadyToInstall;
                            } else {
                                guard.phase = UpdaterPhase::Available;
                                if guard.settings.auto_download_background
                                    && rel.installer_asset.is_some()
                                {
                                    should_bg_download = Some(rel.clone());
                                }
                            }
                        } else {
                            guard.available_release = None;
                            guard.phase = UpdaterPhase::UpToDate;
                        }
                    } else {
                        guard.available_release = None;
                        guard.phase = UpdaterPhase::UpToDate;
                    }
                }
                Err(err) => {
                    guard.last_error = Some(err);
                    guard.phase = if guard.staged_update.is_some() {
                        UpdaterPhase::ReadyToInstall
                    } else {
                        UpdaterPhase::Error
                    };
                }
            }
        }
        self.emit_snapshot(app);

        if let Some(rel) = should_bg_download {
            return self.download_and_verify(app, rel).await;
        }

        self.snapshot()
    }

    pub async fn download_and_verify(
        &self,
        app: Option<&AppHandle>,
        release: ReleaseInfo,
    ) -> UpdateStatusSnapshot {
        let Some(installer_asset) = release.installer_asset.clone() else {
            let mut guard = self.state.lock().unwrap();
            guard.phase = UpdaterPhase::Error;
            guard.last_error =
                Some("Release does not contain a compatible Windows installer (.exe).".to_string());
            let snap = guard.clone();
            drop(guard);
            self.emit_snapshot(app);
            return snap;
        };

        if !is_newer_version(&self.current_version, &release.tag_name) {
            let mut guard = self.state.lock().unwrap();
            guard.phase = UpdaterPhase::UpToDate;
            guard.last_error = Some("Refusing downgrade: installed version is already equal or newer.".to_string());
            let snap = guard.clone();
            drop(guard);
            self.emit_snapshot(app);
            return snap;
        }

        let require_signed = {
            let mut guard = self.state.lock().unwrap();
            if guard.phase == UpdaterPhase::Downloading {
                return guard.clone();
            }
            guard.phase = UpdaterPhase::Downloading;
            guard.last_error = None;
            guard.progress = Some(DownloadProgress {
                bytes_downloaded: 0,
                total_bytes: installer_asset.size,
                percent: 0.0,
                speed_bytes_per_sec: 0.0,
            });
            guard.settings.require_signed
        };
        self.cancel_download.store(false, Ordering::SeqCst);
        self.emit_snapshot(app);

        let result = self
            .download_and_verify_inner(app, &release, &installer_asset, require_signed)
            .await;

        {
            let mut guard = self.state.lock().unwrap();
            match result {
                Ok(staged) => {
                    let _ = save_staged_update(&staged);
                    guard.staged_update = Some(staged);
                    guard.phase = UpdaterPhase::ReadyToInstall;
                    guard.progress = None;
                    guard.last_error = None;
                }
                Err(err) => {
                    guard.phase = if err.contains("Cancelled") {
                        UpdaterPhase::Available
                    } else {
                        UpdaterPhase::Error
                    };
                    guard.progress = None;
                    guard.last_error = Some(err);
                }
            }
        }
        self.emit_snapshot(app);
        self.snapshot()
    }

    async fn download_and_verify_inner(
        &self,
        app: Option<&AppHandle>,
        release: &ReleaseInfo,
        installer_asset: &crate::updater::models::ReleaseAssetInfo,
        require_signed: bool,
    ) -> Result<StagedUpdate, String> {
        // 1. Obtain expected SHA-256 BEFORE executing anything (from asset digest or SHA256SUMS asset)
        let expected_sha256 = self
            .resolve_expected_sha256(release, installer_asset)
            .await?;

        // 2. Prepare staging directory
        let stage_dir = updates_root_dir().join("staging").join(&release.version);
        fs::create_dir_all(&stage_dir)
            .map_err(|e| format!("Failed creating staging directory: {e}"))?;

        let final_path = stage_dir.join(&installer_asset.name);
        let part_path = stage_dir.join(format!("{}.part", installer_asset.name));

        // If already downloaded & verified on disk, reuse it
        if final_path.exists() {
            if let Ok((actual, sig)) =
                verify_downloaded_installer(&final_path, &expected_sha256, require_signed)
            {
                return Ok(StagedUpdate {
                    version: release.version.clone(),
                    tag_name: release.tag_name.clone(),
                    installer_path: final_path.to_string_lossy().to_string(),
                    expected_sha256,
                    actual_sha256: actual,
                    signature_status: sig,
                    release_notes: release.body.clone(),
                    verified_utc: Utc::now().to_rfc3339(),
                });
            }
            let _ = fs::remove_file(&final_path);
        }

        // 3. Stream download with progress and incremental SHA-256
        let dl_client = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| format!("Failed building download client: {e}"))?;

        let resp = dl_client
            .get(&installer_asset.download_url)
            .header(USER_AGENT, format!("WhatsMeta/{}", self.current_version))
            .send()
            .await
            .map_err(|e| format!("Download request failed: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!(
                "Installer download returned HTTP {}.",
                resp.status().as_u16()
            ));
        }

        let total_bytes = resp.content_length().unwrap_or(installer_asset.size);
        let mut out_file = File::create(&part_path)
            .map_err(|e| format!("Failed creating partial download file: {e}"))?;
        let mut hasher = Sha256::new();
        let mut stream = resp.bytes_stream();
        let mut downloaded: u64 = 0;
        let start = Instant::now();
        let mut last_emit = Instant::now();

        while let Some(chunk_res) = stream.next().await {
            if self.cancel_download.load(Ordering::SeqCst) {
                drop(out_file);
                let _ = fs::remove_file(&part_path);
                return Err("Cancelled by user.".to_string());
            }

            let chunk = chunk_res.map_err(|e| {
                let _ = fs::remove_file(&part_path);
                format!("Download stream interrupted: {e}")
            })?;

            out_file.write_all(&chunk).map_err(|e| {
                let _ = fs::remove_file(&part_path);
                format!("Disk write error during download: {e}")
            })?;
            hasher.update(&chunk);
            downloaded += chunk.len() as u64;

            if last_emit.elapsed() >= Duration::from_millis(90) || downloaded == total_bytes {
                let elapsed = start.elapsed().as_secs_f64().max(0.05);
                let speed = downloaded as f64 / elapsed;
                let pct = if total_bytes > 0 {
                    ((downloaded as f64 / total_bytes as f64) * 100.0).min(100.0)
                } else {
                    0.0
                };
                {
                    let mut guard = self.state.lock().unwrap();
                    guard.progress = Some(DownloadProgress {
                        bytes_downloaded: downloaded,
                        total_bytes,
                        percent: pct,
                        speed_bytes_per_sec: speed,
                    });
                }
                self.emit_snapshot(app);
                last_emit = Instant::now();
            }
        }
        out_file
            .flush()
            .map_err(|e| format!("Failed flushing downloaded file: {e}"))?;
        drop(out_file);

        // 4. Transition to Verifying phase
        {
            let mut guard = self.state.lock().unwrap();
            guard.phase = UpdaterPhase::Verifying;
        }
        self.emit_snapshot(app);

        let stream_hash = hex::encode(hasher.finalize());
        if stream_hash != expected_sha256 {
            let _ = fs::remove_file(&part_path);
            return Err(format!(
                "SHA-256 verification failed (expected {expected_sha256}, got {stream_hash}). File discarded."
            ));
        }

        if final_path.exists() {
            let _ = fs::remove_file(&final_path);
        }
        fs::rename(&part_path, &final_path)
            .map_err(|e| format!("Failed finalizing verified installer: {e}"))?;

        let (actual, sig_status) =
            match verify_downloaded_installer(&final_path, &expected_sha256, require_signed) {
                Ok(v) => v,
                Err(e) => {
                    let _ = fs::remove_file(&final_path);
                    return Err(e);
                }
            };

        Ok(StagedUpdate {
            version: release.version.clone(),
            tag_name: release.tag_name.clone(),
            installer_path: final_path.to_string_lossy().to_string(),
            expected_sha256,
            actual_sha256: actual,
            signature_status: sig_status,
            release_notes: release.body.clone(),
            verified_utc: Utc::now().to_rfc3339(),
        })
    }

    async fn resolve_expected_sha256(
        &self,
        release: &ReleaseInfo,
        installer: &crate::updater::models::ReleaseAssetInfo,
    ) -> Result<String, String> {
        if let Some(ref digest) = installer.api_digest_sha256 {
            if digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit()) {
                return Ok(digest.to_ascii_lowercase());
            }
        }

        if let Some(ref cs_asset) = release.checksum_asset {
            let resp = self
                .client
                .get(&cs_asset.download_url)
                .header(USER_AGENT, format!("WhatsMeta/{}", self.current_version))
                .send()
                .await
                .map_err(|e| format!("Failed downloading checksum asset: {e}"))?;
            if resp.status().is_success() {
                let text = resp
                    .text()
                    .await
                    .map_err(|e| format!("Failed reading checksum asset: {e}"))?;
                if let Some(hash) = parse_sha256sums(&text, &installer.name) {
                    return Ok(hash);
                }
            }
        }

        Err("Release provides no SHA-256 checksum asset or digest. Refusing to execute unverified installer.".to_string())
    }

    /// Re-verifies staged installer and spawns it in `--update` mode.
    pub fn launch_staged_update(&self, relaunch: bool, silent: bool) -> Result<(), String> {
        if self.apply_on_exit_guard.swap(true, Ordering::SeqCst) {
            return Ok(());
        }

        let (staged, require_signed) = {
            let guard = self.state.lock().unwrap();
            (guard.staged_update.clone(), guard.settings.require_signed)
        };

        let Some(st) = staged else {
            self.apply_on_exit_guard.store(false, Ordering::SeqCst);
            return Err("No staged update available.".to_string());
        };

        if !is_newer_version(&self.current_version, &st.tag_name) {
            self.apply_on_exit_guard.store(false, Ordering::SeqCst);
            return Err("Staged update is not newer than current version.".to_string());
        }

        let inst_path = PathBuf::from(&st.installer_path);
        if !inst_path.exists() {
            self.apply_on_exit_guard.store(false, Ordering::SeqCst);
            return Err("Staged installer binary is missing from disk.".to_string());
        }

        // Mandatory re-verification right before execution
        verify_downloaded_installer(&inst_path, &st.expected_sha256, require_signed)?;

        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Could not resolve current executable path: {e}"))?;
        let install_dir = current_exe
            .parent()
            .ok_or_else(|| "Could not resolve install directory".to_string())?;
        let pid = std::process::id();

        let mut cmd = Command::new(&inst_path);
        cmd.arg("--update")
            .arg("--target")
            .arg(install_dir)
            .arg("--pid")
            .arg(pid.to_string())
            .arg("--from-version")
            .arg(&self.current_version)
            .arg("--to-version")
            .arg(&st.version);

        if relaunch {
            cmd.arg("--relaunch");
        }
        if silent {
            cmd.arg("--silent");
        }

        #[cfg(windows)]
        if silent {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        if let Err(e) = cmd.spawn() {
            self.apply_on_exit_guard.store(false, Ordering::SeqCst);
            return Err(format!("Failed spawning verified updater installer: {e}"));
        }

        // Remove staged manifest once update handoff has started
        let _ = fs::remove_file(staged_manifest_path());
        Ok(())
    }

    pub fn cancel_download(&self) {
        self.cancel_download.store(true, Ordering::SeqCst);
    }

    pub fn clear_staged(&self, app: Option<&AppHandle>) {
        let mut guard = self.state.lock().unwrap();
        if let Some(st) = guard.staged_update.take() {
            let _ = fs::remove_file(&st.installer_path);
        }
        let _ = fs::remove_file(staged_manifest_path());
        guard.phase = if guard.available_release.is_some() {
            UpdaterPhase::Available
        } else {
            UpdaterPhase::Idle
        };
        drop(guard);
        self.emit_snapshot(app);
    }
}

pub fn updates_root_dir() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data).join("WhatsMeta").join("updates")
    } else {
        std::env::temp_dir().join("WhatsMeta").join("updates")
    }
}

fn settings_path() -> PathBuf {
    updates_root_dir().join("updater-settings.json")
}

fn staged_manifest_path() -> PathBuf {
    updates_root_dir().join("staged-update.json")
}

fn load_settings() -> UpdaterSettings {
    let mut settings: UpdaterSettings = fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if settings.github_repo.eq_ignore_ascii_case("Ramzyayman/WhatsMeta") {
        settings.github_repo = "ramsforge/WhatsMeta".to_string();
        settings.etag = None;
        settings.cached_release = None;
    }
    settings
}

fn save_settings(s: &UpdaterSettings) -> Result<(), String> {
    fs::create_dir_all(updates_root_dir())
        .map_err(|e| format!("Failed creating updates directory: {e}"))?;
    let json =
        serde_json::to_string_pretty(s).map_err(|e| format!("Failed serializing settings: {e}"))?;
    fs::write(settings_path(), json).map_err(|e| format!("Failed saving updater settings: {e}"))
}

fn load_staged_update() -> Option<StagedUpdate> {
    let st: StagedUpdate = fs::read_to_string(staged_manifest_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())?;
    if Path::new(&st.installer_path).exists() && parse_semver_tag(&st.tag_name).is_some() {
        Some(st)
    } else {
        None
    }
}

fn save_staged_update(st: &StagedUpdate) -> Result<(), String> {
    fs::create_dir_all(updates_root_dir())
        .map_err(|e| format!("Failed creating updates directory: {e}"))?;
    let json = serde_json::to_string_pretty(st)
        .map_err(|e| format!("Failed serializing staged update: {e}"))?;
    fs::write(staged_manifest_path(), json)
        .map_err(|e| format!("Failed writing staged update manifest: {e}"))
}

fn cleanup_old_update_dirs() {
    let staging = updates_root_dir().join("staging");
    let _ = fs::remove_dir_all(staging);
}
