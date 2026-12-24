use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdaterSettings {
    pub github_repo: String,
    pub auto_check: bool,
    pub auto_download_background: bool,
    pub include_prereleases: bool,
    pub require_signed: bool,
    pub etag: Option<String>,
    pub last_checked_utc: Option<String>,
    pub cached_release: Option<ReleaseInfo>,
}

impl Default for UpdaterSettings {
    fn default() -> Self {
        Self {
            github_repo: "ramsforge/WhatsMeta".to_string(),
            auto_check: true,
            auto_download_background: true,
            include_prereleases: false,
            require_signed: false,
            etag: None,
            last_checked_utc: None,
            cached_release: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub api_digest_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub version: String,
    pub name: String,
    pub body: String,
    pub published_at: String,
    pub prerelease: bool,
    pub html_url: String,
    pub installer_asset: Option<ReleaseAssetInfo>,
    pub checksum_asset: Option<ReleaseAssetInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SignatureStatus {
    Trusted,
    Unsigned,
    InvalidOrUntrusted { code: String, message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StagedUpdate {
    pub version: String,
    pub tag_name: String,
    pub installer_path: String,
    pub expected_sha256: String,
    pub actual_sha256: String,
    pub signature_status: SignatureStatus,
    pub release_notes: String,
    pub verified_utc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub speed_bytes_per_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UpdaterPhase {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Verifying,
    ReadyToInstall,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateStatusSnapshot {
    pub current_version: String,
    pub phase: UpdaterPhase,
    pub available_release: Option<ReleaseInfo>,
    pub staged_update: Option<StagedUpdate>,
    pub progress: Option<DownloadProgress>,
    pub last_error: Option<String>,
    pub rate_limit_reset_utc: Option<String>,
    pub settings: UpdaterSettings,
}
