use chrono::{DateTime, Utc};
use reqwest::header::{ACCEPT, ETAG, IF_NONE_MATCH, USER_AGENT};
use reqwest::{Client, StatusCode};
use semver::Version;
use serde::Deserialize;

use crate::updater::models::{ReleaseAssetInfo, ReleaseInfo, UpdaterSettings};

#[derive(Debug, Deserialize)]
struct GitHubAssetRaw {
    name: String,
    browser_download_url: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseRaw {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    draft: bool,
    prerelease: bool,
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubAssetRaw>,
}

pub fn parse_semver_tag(tag: &str) -> Option<Version> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    Version::parse(clean).ok()
}

pub fn is_newer_version(current_version: &str, candidate_tag: &str) -> bool {
    let Some(cur) = parse_semver_tag(current_version) else {
        return false;
    };
    let Some(cand) = parse_semver_tag(candidate_tag) else {
        return false;
    };
    cand > cur
}

pub fn select_release_assets(
    assets: &[ReleaseAssetInfo],
) -> (Option<ReleaseAssetInfo>, Option<ReleaseAssetInfo>) {
    // Prefer custom single-window installer (WhatsMeta-Setup*.exe or *Setup*.exe), fallback to x64 NSIS exe
    let installer = assets
        .iter()
        .find(|a| {
            let l = a.name.to_ascii_lowercase();
            l.ends_with(".exe") && !l.contains("uninstall") && l.contains("whatsmeta-setup")
        })
        .or_else(|| {
            assets.iter().find(|a| {
                let l = a.name.to_ascii_lowercase();
                l.ends_with(".exe")
                    && !l.contains("uninstall")
                    && (l.contains("setup") || l.contains("x64"))
            })
        })
        .cloned();

    let checksum = assets
        .iter()
        .find(|a| {
            let l = a.name.to_ascii_lowercase();
            l == "sha256sums.txt" || l == "sha256sums" || l == "checksums.txt"
        })
        .or_else(|| {
            installer.as_ref().and_then(|inst| {
                let expected = format!("{}.sha256", inst.name.to_ascii_lowercase());
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase() == expected)
            })
        })
        .cloned();

    (installer, checksum)
}

pub struct CheckOutcome {
    pub latest_release: Option<ReleaseInfo>,
    pub new_etag: Option<String>,
    pub not_modified: bool,
    pub rate_limit_reset_utc: Option<String>,
}

pub async fn fetch_latest_release(
    client: &Client,
    current_version: &str,
    settings: &UpdaterSettings,
) -> Result<CheckOutcome, String> {
    let repo = settings.github_repo.trim().trim_matches('/');
    if !repo.contains('/') || repo.split('/').count() != 2 {
        return Err(format!(
            "Invalid GitHub repository format '{repo}'. Expected 'owner/repo'."
        ));
    }

    // List recent releases so we cleanly handle prerelease filtering and avoid missing newer stable releases
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=15");
    let mut req = client
        .get(&url)
        .header(USER_AGENT, format!("WhatsMeta/{current_version}"))
        .header(ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");

    if let Some(ref etag) = settings.etag {
        req = req.header(IF_NONE_MATCH, etag);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed connecting to GitHub Releases: {e}"))?;

    let reset_utc = resp
        .headers()
        .get("x-ratelimit-reset")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok())
        .and_then(|ts| DateTime::<Utc>::from_timestamp(ts, 0))
        .map(|dt| dt.to_rfc3339());

    if resp.status() == StatusCode::NOT_MODIFIED {
        return Ok(CheckOutcome {
            latest_release: settings.cached_release.clone(),
            new_etag: settings.etag.clone(),
            not_modified: true,
            rate_limit_reset_utc: reset_utc,
        });
    }

    if resp.status() == StatusCode::FORBIDDEN || resp.status() == StatusCode::TOO_MANY_REQUESTS {
        let msg = match reset_utc {
            Some(ref t) => format!("GitHub API rate limit reached. Resets at {t}."),
            None => "GitHub API rate limit reached. Please retry later.".to_string(),
        };
        return Err(msg);
    }

    if resp.status() == StatusCode::NOT_FOUND {
        return Err(format!("GitHub repository or releases not found for '{repo}'."));
    }

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub API returned HTTP {}.",
            resp.status().as_u16()
        ));
    }

    let new_etag = resp
        .headers()
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    let raw_list: Vec<GitHubReleaseRaw> = resp
        .json()
        .await
        .map_err(|e| format!("Failed parsing GitHub release JSON: {e}"))?;

    // Find highest valid SemVer release matching prerelease policy
    let mut best: Option<(Version, ReleaseInfo)> = None;
    for raw in raw_list {
        if raw.draft {
            continue;
        }
        let Some(ver) = parse_semver_tag(&raw.tag_name) else {
            continue;
        };
        let is_pre = raw.prerelease || !ver.pre.is_empty();
        if is_pre && !settings.include_prereleases {
            continue;
        }

        let mapped_assets: Vec<ReleaseAssetInfo> = raw
            .assets
            .into_iter()
            .map(|a| {
                let api_digest = a
                    .digest
                    .as_deref()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(|h| h.trim().to_ascii_lowercase());
                ReleaseAssetInfo {
                    name: a.name,
                    download_url: a.browser_download_url,
                    size: a.size,
                    api_digest_sha256: api_digest,
                }
            })
            .collect();

        let (installer_asset, checksum_asset) = select_release_assets(&mapped_assets);
        let info = ReleaseInfo {
            tag_name: raw.tag_name,
            version: ver.to_string(),
            name: raw.name.unwrap_or_else(|| format!("v{ver}")),
            body: raw.body.unwrap_or_default(),
            published_at: raw.published_at.unwrap_or_default(),
            prerelease: is_pre,
            html_url: raw.html_url,
            installer_asset,
            checksum_asset,
        };

        if let Some((ref best_ver, _)) = best {
            if &ver > best_ver {
                best = Some((ver, info));
            }
        } else {
            best = Some((ver, info));
        }
    }

    Ok(CheckOutcome {
        latest_release: best.map(|(_, info)| info),
        new_etag,
        not_modified: false,
        rate_limit_reset_utc: reset_utc,
    })
}
