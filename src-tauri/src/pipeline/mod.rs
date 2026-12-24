use std::collections::HashSet;
use std::fs::{self, FileTimes};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chrono::{DateTime, Utc};
use image::{DynamicImage, GenericImageView, ImageFormat};
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;

use crate::ai;
use crate::containers;
use crate::exiftool::ExifToolPool;
use crate::models::{
    ApplyResult, BatchProgressEvent, BatchRunReport, BatchScanItem, DiffEntry, DiffPreview,
    EditPlan, FileSummary, ImageInspectionResult, MetadataTag, NtfsStreamInfo, OutputOptions,
    PreviewAssets, PngTextChunkEdit, RiskLevel, RiskSummary, StripPreset, TagSource,
};
use crate::os_meta;
use crate::stealth;

const SUPPORTED_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "avif", "heic", "heif", "jxl", "jp2", "j2k", "tif",
    "tiff", "dng", "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2", "pef", "srw", "psd", "psb",
    "tga", "dds", "bmp", "ico", "svg", "exr",
];

pub fn is_supported_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn expand_input_paths(paths: &[String], recursive: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for raw in paths {
        let p = Path::new(raw);
        if p.is_file() {
            let norm = p.to_string_lossy().to_string();
            if seen.insert(norm.clone()) {
                out.push(norm);
            }
        } else if p.is_dir() {
            let walker = if recursive {
                WalkDir::new(p)
            } else {
                WalkDir::new(p).max_depth(1)
            };
            for entry in walker.into_iter().flatten() {
                if entry.file_type().is_file() && is_supported_image_ext(entry.path()) {
                    let norm = entry.path().to_string_lossy().to_string();
                    if seen.insert(norm.clone()) {
                        out.push(norm);
                    }
                }
            }
        }
    }
    out
}

pub fn inspect_image(pool: &ExifToolPool, path: &Path) -> Result<ImageInspectionResult, String> {
    if !path.exists() {
        return Err(format!("File does not exist: {}", path.display()));
    }

    let raw_bytes =
        fs::read(path).map_err(|e| format!("Failed reading {}: {e}", path.display()))?;
    let meta = fs::metadata(path).map_err(|e| format!("Failed reading fs metadata: {e}"))?;

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let detected_format = containers::detect_format(&raw_bytes, &ext).to_string();
    let mime_type = format_to_mime(&detected_format).to_string();
    let sha256 = hex::encode(Sha256::digest(&raw_bytes));

    let file_summary = FileSummary {
        path: path.to_string_lossy().to_string(),
        file_name,
        extension: ext.clone(),
        detected_format: detected_format.clone(),
        mime_type,
        byte_size: raw_bytes.len() as u64,
        sha256,
        created_utc: meta.created().ok().map(fmt_systime),
        modified_utc: meta.modified().ok().map(fmt_systime),
        accessed_utc: meta.accessed().ok().map(fmt_systime),
        is_readonly: meta.permissions().readonly(),
    };

    let mut warnings = Vec::new();
    let container_report = containers::inspect_container(&raw_bytes, &ext);
    let ntfs_streams = os_meta::inspect_streams(path);

    let (mut tags, et_warnings) = if pool.is_available() {
        match pool.read_all_tags(path) {
            Ok((t, w)) => (t, w),
            Err(e) => {
                warnings.push(e);
                (Vec::new(), Vec::new())
            }
        }
    } else {
        warnings.push("ExifTool sidecar unavailable; showing native parser tags only.".to_string());
        (Vec::new(), Vec::new())
    };
    warnings.extend(et_warnings);

    // Decode pixels in memory once (with path-extension hint for formats like TGA without magic headers)
    let decoded_img = decode_image_with_hint(path, &raw_bytes);
    let stealth_lsb = decoded_img.as_ref().and_then(stealth::scan_image);

    // For PNG, supplement any text chunks ExifTool skipped/merged so every chunk is editable/visible
    if detected_format == "PNG" {
        for (idx, (_ty, kw, val)) in containers::png::extract_all_text_chunks(&raw_bytes)
            .into_iter()
            .enumerate()
        {
            let already = tags.iter().any(|t| {
                t.group_family1 == "PNG"
                    && t.tag_key.eq_ignore_ascii_case(&kw)
                    && t.value == val
            });
            if !already {
                let (is_ai, is_priv, risk) = crate::exiftool::classify_tag("PNG", "PNG", &kw, &val);
                tags.push(MetadataTag {
                    id: format!("PNG:{kw}#native_{idx}"),
                    group_family0: "PNG".to_string(),
                    group_family1: "PNG".to_string(),
                    group_family3: "Main".to_string(),
                    tag_key: kw.clone(),
                    writable_key: format!("PNG:{kw}"),
                    label: kw,
                    byte_len: val.len(),
                    value: val.clone(),
                    raw_value_json: serde_json::Value::String(val),
                    value_type: "string".to_string(),
                    writable: true,
                    is_ai_related: is_ai,
                    is_privacy_sensitive: is_priv,
                    risk_level: risk,
                    source: TagSource::NativeContainer,
                });
            }
        }
    }

    let ai_report = ai::inspect_ai_metadata(
        path,
        &detected_format,
        &raw_bytes,
        &tags,
        stealth_lsb.clone(),
    );

    // Inject synthetic forensic tags for Stealth LSB & NTFS ADS & C2PA summary so they appear in "All Metadata" search too
    if let Some(ref st) = stealth_lsb {
        tags.push(MetadataTag {
            id: "StealthLSB:Payload#0".to_string(),
            group_family0: "StealthLSB".to_string(),
            group_family1: "StealthLSB".to_string(),
            group_family3: st.mode.clone(),
            tag_key: "StealthPNGInfo".to_string(),
            writable_key: String::new(),
            label: format!("Stealth LSB ({})", st.mode),
            byte_len: st.byte_length,
            value: st.decoded_text.clone(),
            raw_value_json: st
                .parsed_json
                .clone()
                .unwrap_or_else(|| serde_json::Value::String(st.decoded_text.clone())),
            value_type: if st.parsed_json.is_some() {
                "object".to_string()
            } else {
                "string".to_string()
            },
            writable: false,
            is_ai_related: true,
            is_privacy_sensitive: true,
            risk_level: RiskLevel::Critical,
            source: TagSource::StealthLsb,
        });
    }

    for (idx, stream) in ntfs_streams.iter().enumerate() {
        let mut summary = stream.content_preview.clone().unwrap_or_default();
        if summary.is_empty() {
            summary = format!("{} bytes", stream.byte_size);
        }
        tags.push(MetadataTag {
            id: format!("NTFS:ADS#{idx}"),
            group_family0: "NTFS_ADS".to_string(),
            group_family1: "NTFS".to_string(),
            group_family3: "FileSystem".to_string(),
            tag_key: stream.stream_name.clone(),
            writable_key: String::new(),
            label: format!("NTFS Alternate Data Stream ({})", stream.stream_name),
            byte_len: stream.byte_size as usize,
            value: summary.clone(),
            raw_value_json: serde_json::Value::String(summary),
            value_type: "string".to_string(),
            writable: false,
            is_ai_related: false,
            is_privacy_sensitive: true,
            risk_level: if stream.host_url.is_some() || stream.referrer_url.is_some() {
                RiskLevel::Critical
            } else {
                RiskLevel::High
            },
            source: TagSource::NtfsAds,
        });
    }

    if let Some(ref c2pa_rep) = ai_report.c2pa {
        if !tags.iter().any(|t| t.group_family0 == "JUMBF") {
            tags.push(MetadataTag {
                id: "C2PA:Manifest#0".to_string(),
                group_family0: "C2PA".to_string(),
                group_family1: "C2PA".to_string(),
                group_family3: "Main".to_string(),
                tag_key: "ContentCredentials".to_string(),
                writable_key: String::new(),
                label: "C2PA Content Credentials".to_string(),
                byte_len: c2pa_rep.raw_manifest_json.len(),
                value: c2pa_rep
                    .active_generator
                    .clone()
                    .unwrap_or_else(|| c2pa_rep.validation_state.clone()),
                raw_value_json: serde_json::from_str(&c2pa_rep.raw_manifest_json)
                    .unwrap_or(serde_json::Value::String(c2pa_rep.raw_manifest_json.clone())),
                value_type: "object".to_string(),
                writable: false,
                is_ai_related: true,
                is_privacy_sensitive: true,
                risk_level: RiskLevel::High,
                source: TagSource::C2pa,
            });
        }
    }

    let preview = build_preview_assets(
        pool,
        path,
        &detected_format,
        &raw_bytes,
        decoded_img.as_ref(),
        &tags,
    );

    let risk_summary = compute_risk_summary(&tags, &ai_report, &container_report, &ntfs_streams);

    Ok(ImageInspectionResult {
        file: file_summary,
        preview,
        tags,
        ai: ai_report,
        containers: container_report,
        ntfs_streams,
        risk_summary,
        warnings,
    })
}

pub fn batch_scan_file(pool: &ExifToolPool, path: &Path) -> BatchScanItem {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let byte_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    match inspect_image(pool, path) {
        Ok(res) => BatchScanItem {
            path: res.file.path,
            file_name: res.file.file_name,
            extension: res.file.extension,
            byte_size: res.file.byte_size,
            detected_format: res.file.detected_format,
            risk_summary: res.risk_summary,
            error: None,
        },
        Err(err) => BatchScanItem {
            path: path.to_string_lossy().to_string(),
            file_name,
            extension: ext,
            byte_size,
            detected_format: "Unknown".to_string(),
            risk_summary: RiskSummary {
                has_gps: false,
                gps_coordinates: None,
                has_device_serial: false,
                has_ai_metadata: false,
                has_c2pa: false,
                has_stealth_lsb: false,
                has_zone_identifier: false,
                has_embedded_thumbnail: false,
                has_trailing_bytes: false,
                has_icc_profile: false,
                total_metadata_tags: 0,
                writable_tags: 0,
            },
            error: Some(err),
        },
    }
}

pub fn preview_diff(
    pool: &ExifToolPool,
    path: &Path,
    plan: &EditPlan,
) -> Result<DiffPreview, String> {
    let info = inspect_image(pool, path)?;
    let mut entries = Vec::new();
    let mut warnings = Vec::new();

    match plan.mode {
        StripPreset::StripAllKeepIcc | StripPreset::StripStrictZero => {
            let keep_icc = plan.mode == StripPreset::StripAllKeepIcc && plan.keep_icc;
            for tag in &info.tags {
                if crate::exiftool::is_structural_header_tag(&tag.group_family0, &tag.tag_key) {
                    continue;
                }
                if keep_icc && tag.group_family0 == "ICC_Profile" {
                    entries.push(DiffEntry {
                        category: "Color Profile".to_string(),
                        target: tag.writable_key.clone(),
                        action: "KEEP".to_string(),
                        old_value: Some(truncate_val(&tag.value)),
                        new_value: Some(truncate_val(&tag.value)),
                    });
                    continue;
                }
                entries.push(DiffEntry {
                    category: tag.group_family0.clone(),
                    target: if tag.writable_key.is_empty() {
                        tag.tag_key.clone()
                    } else {
                        tag.writable_key.clone()
                    },
                    action: "DELETE".to_string(),
                    old_value: Some(truncate_val(&tag.value)),
                    new_value: None,
                });
            }
            if !keep_icc && info.risk_summary.has_icc_profile {
                warnings.push(
                    "ICC Color Profile will be stripped. Wide-gamut (Display P3 / AdobeRGB) colors may appear slightly shifted in color-managed apps."
                        .to_string(),
                );
            }
        }
        StripPreset::StripAiOnly => {
            for tag in &info.tags {
                if tag.is_ai_related {
                    entries.push(DiffEntry {
                        category: "AI Metadata".to_string(),
                        target: if tag.writable_key.is_empty() {
                            tag.tag_key.clone()
                        } else {
                            tag.writable_key.clone()
                        },
                        action: "DELETE".to_string(),
                        old_value: Some(truncate_val(&tag.value)),
                        new_value: None,
                    });
                }
            }
        }
        StripPreset::StripPrivacyLocationOnly => {
            for tag in &info.tags {
                if tag.is_privacy_sensitive && !tag.is_ai_related {
                    entries.push(DiffEntry {
                        category: "Privacy / Location".to_string(),
                        target: if tag.writable_key.is_empty() {
                            tag.tag_key.clone()
                        } else {
                            tag.writable_key.clone()
                        },
                        action: "DELETE".to_string(),
                        old_value: Some(truncate_val(&tag.value)),
                        new_value: None,
                    });
                }
            }
        }
        StripPreset::NuclearPixelReencode => {
            let target_fmt = plan
                .nuclear_target_format
                .clone()
                .unwrap_or_else(|| "png".to_string());
            entries.push(DiffEntry {
                category: "Nuclear Pixel Re-encode".to_string(),
                target: format!("ALL Containers, Tags, Profiles, Thumbnails, Stealth LSB -> {target_fmt}"),
                action: "RE-ENCODE".to_string(),
                old_value: Some(format!("{} tags, {} bytes", info.tags.len(), info.file.byte_size)),
                new_value: Some(format!("Clean {target_fmt} pixel stream (0 metadata)")),
            });
            if target_fmt.eq_ignore_ascii_case("jpeg") || target_fmt.eq_ignore_ascii_case("jpg") {
                warnings.push("Nuclear JPEG target is lossy compression; choose PNG or WebP lossless for zero pixel quality loss.".to_string());
            }
        }
        StripPreset::CustomEdits => {
            for op in &plan.tag_updates {
                let existing = info
                    .tags
                    .iter()
                    .find(|t| t.writable_key.eq_ignore_ascii_case(&op.writable_key));
                entries.push(DiffEntry {
                    category: "Metadata Tag".to_string(),
                    target: op.writable_key.clone(),
                    action: if op.is_delete {
                        "DELETE".to_string()
                    } else if existing.is_some() {
                        "MODIFY".to_string()
                    } else {
                        "ADD".to_string()
                    },
                    old_value: existing.map(|t| truncate_val(&t.value)),
                    new_value: if op.is_delete {
                        None
                    } else {
                        op.value.as_ref().map(|s| truncate_val(s))
                    },
                });
            }
            for pe in &plan.png_text_edits {
                entries.push(DiffEntry {
                    category: "PNG Text Chunk".to_string(),
                    target: pe.keyword.clone(),
                    action: if pe.is_delete {
                        "DELETE".to_string()
                    } else {
                        "SET".to_string()
                    },
                    old_value: None,
                    new_value: if pe.is_delete {
                        None
                    } else {
                        pe.text.as_ref().map(|s| truncate_val(s))
                    },
                });
            }
            for ch in &plan.chunk_removals {
                entries.push(DiffEntry {
                    category: "Container Chunk".to_string(),
                    target: format!("{} @ {:#X}", ch.id, ch.offset),
                    action: "REMOVE CHUNK".to_string(),
                    old_value: None,
                    new_value: None,
                });
            }
        }
    }

    if info.risk_summary.has_c2pa
        && plan.mode == StripPreset::CustomEdits
        && (!plan.tag_updates.is_empty() || !plan.png_text_edits.is_empty() || !plan.chunk_removals.is_empty())
    {
        warnings.push("Editing bytes or tags on a C2PA-signed image invalidates its cryptographic Content Credentials signature.".to_string());
    }
    if plan.strip_trailing_bytes && info.risk_summary.has_trailing_bytes {
        entries.push(DiffEntry {
            category: "Container".to_string(),
            target: "Trailing EOF Bytes".to_string(),
            action: "TRUNCATE".to_string(),
            old_value: info
                .containers
                .trailing_bytes
                .as_ref()
                .map(|t| format!("{} bytes", t.length)),
            new_value: Some("0 bytes".to_string()),
        });
    }
    if plan.strip_stealth_lsb && info.risk_summary.has_stealth_lsb {
        entries.push(DiffEntry {
            category: "Stealth LSB".to_string(),
            target: "Alpha / RGB Hidden Payload".to_string(),
            action: "WIPE BITS".to_string(),
            old_value: info
                .ai
                .stealth_lsb
                .as_ref()
                .map(|s| format!("{} ({} bytes)", s.mode, s.byte_length)),
            new_value: Some("Neutralized".to_string()),
        });
    }
    if plan.strip_ntfs_ads && !info.ntfs_streams.is_empty() {
        for s in &info.ntfs_streams {
            entries.push(DiffEntry {
                category: "NTFS Stream".to_string(),
                target: s.stream_name.clone(),
                action: "DELETE ADS".to_string(),
                old_value: s.host_url.clone().or_else(|| s.zone_id.clone()),
                new_value: None,
            });
        }
    }

    let count = entries.len();
    Ok(DiffPreview {
        mode: plan.mode.clone(),
        entries,
        warnings,
        estimated_actions_count: count,
    })
}

pub fn apply_changes(
    pool: &ExifToolPool,
    src_path: &Path,
    plan: &EditPlan,
    output_opts: &OutputOptions,
) -> ApplyResult {
    let before_res = inspect_image(pool, src_path);
    let before_tag_count = before_res
        .as_ref()
        .map(|r| r.risk_summary.total_metadata_tags)
        .unwrap_or(0);
    let before_byte_size = fs::metadata(src_path).map(|m| m.len()).unwrap_or(0);

    let dest_path = resolve_destination_path(src_path, plan, output_opts);

    match apply_changes_inner(pool, src_path, &dest_path, plan, output_opts, before_res.as_ref().ok()) {
        Ok((stealth_cleaned, ads_cleaned, mut warnings)) => {
            let after_byte_size = fs::metadata(&dest_path).map(|m| m.len()).unwrap_or(0);
            let after_tag_count = inspect_image(pool, &dest_path)
                .map(|r| r.risk_summary.total_metadata_tags)
                .unwrap_or_else(|e| {
                    warnings.push(format!("Post-write verification warning: {e}"));
                    0
                });

            ApplyResult {
                source_path: src_path.to_string_lossy().to_string(),
                output_path: dest_path.to_string_lossy().to_string(),
                success: true,
                before_tag_count,
                after_tag_count,
                before_byte_size,
                after_byte_size,
                stealth_cleaned,
                ads_cleaned,
                warnings,
                error: None,
            }
        }
        Err(err) => ApplyResult {
            source_path: src_path.to_string_lossy().to_string(),
            output_path: dest_path.to_string_lossy().to_string(),
            success: false,
            before_tag_count,
            after_tag_count: before_tag_count,
            before_byte_size,
            after_byte_size: before_byte_size,
            stealth_cleaned: false,
            ads_cleaned: false,
            warnings: Vec::new(),
            error: Some(err),
        },
    }
}

fn apply_changes_inner(
    pool: &ExifToolPool,
    src_path: &Path,
    dest_path: &Path,
    plan: &EditPlan,
    output_opts: &OutputOptions,
    before_inspection: Option<&ImageInspectionResult>,
) -> Result<(bool, bool, Vec<String>), String> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating destination directory: {e}"))?;
    }

    let orig_meta = fs::metadata(src_path).ok();
    let dest_parent = dest_path.parent().unwrap_or_else(|| Path::new("."));
    let temp_work = tempfile::Builder::new()
        .prefix(".whatsmeta_tmp_")
        .suffix(&format!(
            ".{}",
            dest_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("tmp")
        ))
        .tempfile_in(dest_parent)
        .map_err(|e| format!("Failed creating atomic temp file: {e}"))?;
    // Close open File handle immediately on Windows so ExifTool can write/replace cleanly
    let persisted = temp_work.into_temp_path();
    let temp_path = persisted.to_path_buf();

    let mut warnings = Vec::new();
    let mut stealth_cleaned = false;

    if plan.mode == StripPreset::NuclearPixelReencode {
        nuclear_reencode(pool, src_path, &temp_path, plan)?;
        stealth_cleaned = before_inspection
            .map(|r| r.risk_summary.has_stealth_lsb)
            .unwrap_or(false);
    } else {
        fs::copy(src_path, &temp_path)
            .map_err(|e| format!("Failed copying source to temp workspace: {e}"))?;

        let raw_bytes = fs::read(&temp_path)
            .map_err(|e| format!("Failed reading temp image bytes: {e}"))?;
        let ext = src_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let format = containers::detect_format(&raw_bytes, ext);

        let should_clean_stealth = plan.strip_stealth_lsb
            || matches!(
                plan.mode,
                StripPreset::StripAllKeepIcc
                    | StripPreset::StripStrictZero
                    | StripPreset::StripAiOnly
            );

        if should_clean_stealth {
            let stealth_was_cleaned = stealth::clean_stealth_lsb(&temp_path, &temp_path)?;
            stealth_cleaned = stealth_was_cleaned;
            if stealth_was_cleaned {
                if format == "PNG" {
                    // Preserve original ancillary PNG chunks (such as iCCP/eXIf/non-AI chunks)
                    // so subsequent preset filtering handles chunk removal accurately.
                    let reencoded = fs::read(&temp_path)
                        .map_err(|e| format!("Failed reading stealth-cleaned PNG: {e}"))?;
                    let restored = containers::png::transplant_ancillary_chunks(&raw_bytes, &reencoded)?;
                    fs::write(&temp_path, restored)
                        .map_err(|e| format!("Failed restoring PNG ancillary chunks: {e}"))?;
                } else if plan.mode != StripPreset::StripAllKeepIcc
                    && plan.mode != StripPreset::StripStrictZero
                    && pool.is_available()
                {
                    if let Err(e) = pool.copy_all_tags_from(src_path, &temp_path) {
                        warnings.push(format!("Could not re-attach non-stealth tags: {e}"));
                    }
                }
            }
        }

        match plan.mode {
            StripPreset::StripAllKeepIcc | StripPreset::StripStrictZero => {
                let keep_icc = plan.mode == StripPreset::StripAllKeepIcc && plan.keep_icc;
                let strip_trailing = plan.strip_trailing_bytes;
                let cur_bytes = fs::read(&temp_path)
                    .map_err(|e| format!("Failed reading temp bytes: {e}"))?;

                // First run native surgical container strip for formats we parse cleanly
                if let Some(stripped) =
                    containers::strip_container_lossless(format, &cur_bytes, keep_icc, strip_trailing)?
                {
                    fs::write(&temp_path, stripped)
                        .map_err(|e| format!("Failed writing stripped bytes: {e}"))?;
                }

                // Then run ExifTool `-all=` on formats where IFD/XMP/ISOBMFF/8BIM/TIFF tags live
                if pool.is_available()
                    && !matches!(format, "PNG" | "SVG" | "TGA" | "DDS" | "BMP" | "GIF")
                {
                    let et_warn = pool.apply_edits_in_place(
                        &temp_path,
                        true,
                        keep_icc,
                        &[],
                        &[],
                    )?;
                    warnings.extend(et_warn);
                }

                // Final safety pass on JPEG/WebP trailing bytes after ExifTool
                if strip_trailing && matches!(format, "JPEG" | "WebP" | "PNG" | "GIF") {
                    let post = fs::read(&temp_path).unwrap_or_default();
                    if let Some(stripped) =
                        containers::strip_container_lossless(format, &post, keep_icc, true)?
                    {
                        let _ = fs::write(&temp_path, stripped);
                    }
                }
            }
            StripPreset::StripAiOnly => {
                let cur_bytes = fs::read(&temp_path)
                    .map_err(|e| format!("Failed reading temp bytes: {e}"))?;

                if format == "PNG" {
                    // Delete all AI PNG text chunks + caBX C2PA chunk natively
                    let ai_keywords = [
                        "parameters",
                        "prompt",
                        "workflow",
                        "invokeai_metadata",
                        "invokeai_workflow",
                        "sd-metadata",
                        "Dream",
                    ];
                    let mut edits: Vec<PngTextChunkEdit> = ai_keywords
                        .iter()
                        .map(|kw| PngTextChunkEdit {
                            keyword: kw.to_string(),
                            text: None,
                            is_delete: true,
                        })
                        .collect();

                    // Also delete NovelAI / Midjourney comment/description if AI detected
                    if before_inspection.and_then(|r| r.ai.novelai.as_ref()).is_some() {
                        for kw in ["Title", "Description", "Software", "Source", "Comment"] {
                            edits.push(PngTextChunkEdit {
                                keyword: kw.to_string(),
                                text: None,
                                is_delete: true,
                            });
                        }
                    }
                    if before_inspection.and_then(|r| r.ai.midjourney.as_ref()).is_some() {
                        for kw in ["Description", "Author", "Creation Time", "Software"] {
                            edits.push(PngTextChunkEdit {
                                keyword: kw.to_string(),
                                text: None,
                                is_delete: true,
                            });
                        }
                    }
                    let mut updated = containers::edit_png_text(&cur_bytes, &edits)?;

                    // Remove caBX / eXIf AI chunks if present
                    let rep = containers::inspect_container(&updated, "png");
                    let rem_targets: Vec<_> = rep
                        .chunks
                        .iter()
                        .filter(|c| c.id == "caBX")
                        .map(|c| crate::models::ChunkRemovalTarget {
                            index: c.index,
                            id: c.id.clone(),
                            offset: c.offset,
                        })
                        .collect();
                    if !rem_targets.is_empty() {
                        if let Some(clean) =
                            containers::remove_specific_chunks("PNG", &updated, &rem_targets, false)?
                        {
                            updated = clean;
                        }
                    }
                    fs::write(&temp_path, updated)
                        .map_err(|e| format!("Failed writing AI-stripped PNG: {e}"))?;
                }

                // Also run ExifTool AI deletions (handles JPEG/WebP/AVIF/HEIC/TIFF/EXIF/XMP/IPTC/JUMBF)
                if pool.is_available() {
                    let tags = before_inspection
                        .map(|r| r.tags.clone())
                        .unwrap_or_else(|| pool.read_all_tags(&temp_path).map(|(t, _)| t).unwrap_or_default());
                    let del_keys = ai::ai_tag_deletion_targets(&tags);
                    if !del_keys.is_empty() {
                        let et_warn = pool.apply_edits_in_place(
                            &temp_path,
                            false,
                            true,
                            &del_keys,
                            &[],
                        )?;
                        warnings.extend(et_warn);
                    }
                }

                // Remove JPEG APP11 (C2PA JUMBF) natively if present
                if format == "JPEG" {
                    let post = fs::read(&temp_path).unwrap_or_default();
                    let rep = containers::inspect_container(&post, "jpg");
                    let app11: Vec<_> = rep
                        .chunks
                        .iter()
                        .filter(|c| c.id == "APP11")
                        .map(|c| crate::models::ChunkRemovalTarget {
                            index: c.index,
                            id: c.id.clone(),
                            offset: c.offset,
                        })
                        .collect();
                    if !app11.is_empty() {
                        if let Some(clean) =
                            containers::remove_specific_chunks("JPEG", &post, &app11, false)?
                        {
                            let _ = fs::write(&temp_path, clean);
                        }
                    }
                }
            }
            StripPreset::StripPrivacyLocationOnly => {
                if pool.is_available() {
                    let tags = before_inspection
                        .map(|r| r.tags.clone())
                        .unwrap_or_else(|| pool.read_all_tags(&temp_path).map(|(t, _)| t).unwrap_or_default());
                    let mut del_keys: Vec<String> = tags
                        .iter()
                        .filter(|t| t.is_privacy_sensitive && !t.is_ai_related && t.writable && !t.writable_key.is_empty())
                        .map(|t| t.writable_key.clone())
                        .collect();
                    if tags.iter().any(|t| t.group_family1 == "GPS") {
                        del_keys.push("GPS:all".to_string());
                    }
                    if plan.strip_thumbnail {
                        del_keys.push("ThumbnailImage".to_string());
                    }
                    if !del_keys.is_empty() {
                        let et_warn = pool.apply_edits_in_place(
                            &temp_path,
                            false,
                            true,
                            &del_keys,
                            &[],
                        )?;
                        warnings.extend(et_warn);
                    }
                }
            }
            StripPreset::CustomEdits => {
                // 1. Native PNG text chunk edits
                if format == "PNG" && !plan.png_text_edits.is_empty() {
                    let cur = fs::read(&temp_path)
                        .map_err(|e| format!("Failed reading PNG for text edits: {e}"))?;
                    let updated = containers::edit_png_text(&cur, &plan.png_text_edits)?;
                    fs::write(&temp_path, updated)
                        .map_err(|e| format!("Failed writing PNG text edits: {e}"))?;
                }

                // 2. Native surgical container chunk removals / trailing byte truncation
                if !plan.chunk_removals.is_empty() || plan.strip_trailing_bytes {
                    let cur = fs::read(&temp_path)
                        .map_err(|e| format!("Failed reading bytes for chunk removal: {e}"))?;
                    if let Some(updated) = containers::remove_specific_chunks(
                        format,
                        &cur,
                        &plan.chunk_removals,
                        plan.strip_trailing_bytes,
                    )? {
                        fs::write(&temp_path, updated)
                            .map_err(|e| format!("Failed writing chunk edits: {e}"))?;
                    }
                }

                // 3. ExifTool tag writes & deletions
                if !plan.tag_updates.is_empty() {
                    if !pool.is_available() {
                        return Err("ExifTool is required for tag editing but is unavailable.".to_string());
                    }
                    let mut deletes = Vec::new();
                    let mut writes = Vec::new();
                    for op in &plan.tag_updates {
                        if op.is_delete {
                            deletes.push(op.writable_key.clone());
                        } else if let Some(ref val) = op.value {
                            writes.push((op.writable_key.clone(), val.clone()));
                        }
                    }
                    if plan.strip_thumbnail {
                        deletes.push("ThumbnailImage".to_string());
                    }
                    let et_warn = pool.apply_edits_in_place(
                        &temp_path,
                        false,
                        true,
                        &deletes,
                        &writes,
                    )?;
                    warnings.extend(et_warn);
                }
            }
            StripPreset::NuclearPixelReencode => {}
        }
    }

    // Create backup if overwriting in place
    if output_opts.overwrite_in_place && output_opts.create_backup && dest_path == src_path {
        let bak_name = format!(
            "{}.bak",
            src_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "image".to_string())
        );
        let bak_path = src_path.with_file_name(bak_name);
        fs::copy(src_path, &bak_path)
            .map_err(|e| format!("Failed creating .bak backup at {}: {e}", bak_path.display()))?;
    }

    // Atomic persist (copy/replace into destination)
    if dest_path.exists() {
        // Clear read-only bit if overwriting intentionally
        if let Ok(mut perms) = fs::metadata(dest_path).map(|m| m.permissions()) {
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = fs::set_permissions(dest_path, perms);
            }
        }
        fs::remove_file(dest_path)
            .map_err(|e| format!("Failed replacing destination file {}: {e}", dest_path.display()))?;
    }
    persisted
        .persist(dest_path)
        .map_err(|e| format!("Failed finalizing output file {}: {}", dest_path.display(), e.error))?;

    // Preserve timestamps if configured
    if output_opts.preserve_timestamps {
        if let Some(m) = orig_meta {
            let mut times = FileTimes::new();
            if let Ok(mod_t) = m.modified() {
                times = times.set_modified(mod_t);
            }
            if let Ok(acc_t) = m.accessed() {
                times = times.set_accessed(acc_t);
            }
            if let Ok(f) = fs::File::options().write(true).open(dest_path) {
                let _ = f.set_times(times);
            }
        }
    }

    // Strip NTFS Alternate Data Streams (Zone.Identifier etc.)
    let ads_cleaned = if plan.strip_ntfs_ads
        || matches!(
            plan.mode,
            StripPreset::StripAllKeepIcc
                | StripPreset::StripStrictZero
                | StripPreset::StripPrivacyLocationOnly
                | StripPreset::NuclearPixelReencode
        ) {
        os_meta::strip_alternate_data_streams(dest_path)?
    } else {
        false
    };

    Ok((stealth_cleaned, ads_cleaned, warnings))
}

fn decode_image_with_hint(path: &Path, bytes: &[u8]) -> Option<DynamicImage> {
    if let Ok(img) = image::load_from_memory(bytes) {
        return Some(img);
    }
    if let Ok(fmt) = ImageFormat::from_path(path) {
        if let Ok(img) = image::load_from_memory_with_format(bytes, fmt) {
            return Some(img);
        }
    }
    None
}

fn nuclear_reencode(
    pool: &ExifToolPool,
    src_path: &Path,
    temp_path: &Path,
    plan: &EditPlan,
) -> Result<(), String> {
    let bytes = fs::read(src_path).map_err(|e| format!("Failed reading file: {e}"))?;
    let dyn_img = match decode_image_with_hint(src_path, &bytes) {
        Some(img) => img,
        None => {
            // Fallback for RAW/HEIC/PSD previews via ExifTool
            let preview_bytes = pool
                .extract_binary_tag(src_path, "PreviewImage")
                .or_else(|| pool.extract_binary_tag(src_path, "JpgFromRaw"));
            if let Some(pb) = preview_bytes {
                image::load_from_memory(&pb).map_err(|e| {
                    format!("Could not decode raw pixels or embedded preview ({e})")
                })?
            } else {
                return Err("Nuclear decode failed: unsupported or unrecognized pixel format".to_string());
            }
        }
    };

    let fmt_str = plan
        .nuclear_target_format
        .as_deref()
        .unwrap_or("png")
        .to_ascii_lowercase();

    match fmt_str.as_str() {
        "jpeg" | "jpg" => {
            let quality = plan.nuclear_jpeg_quality.unwrap_or(95).clamp(1, 100);
            let rgb = dyn_img.to_rgb8();
            let mut file = fs::File::create(temp_path)
                .map_err(|e| format!("Failed creating output JPEG: {e}"))?;
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, quality);
            enc.encode_image(&rgb)
                .map_err(|e| format!("Failed encoding clean JPEG: {e}"))?;
        }
        "webp" => {
            dyn_img
                .save_with_format(temp_path, ImageFormat::WebP)
                .map_err(|e| format!("Failed encoding clean WebP: {e}"))?;
        }
        "tiff" | "tif" => {
            dyn_img
                .save_with_format(temp_path, ImageFormat::Tiff)
                .map_err(|e| format!("Failed encoding clean TIFF: {e}"))?;
        }
        "bmp" => {
            dyn_img
                .save_with_format(temp_path, ImageFormat::Bmp)
                .map_err(|e| format!("Failed encoding clean BMP: {e}"))?;
        }
        "tga" => {
            dyn_img
                .save_with_format(temp_path, ImageFormat::Tga)
                .map_err(|e| format!("Failed encoding clean TGA: {e}"))?;
        }
        _ => {
            dyn_img
                .save_with_format(temp_path, ImageFormat::Png)
                .map_err(|e| format!("Failed encoding clean PNG: {e}"))?;
        }
    }

    Ok(())
}

pub fn resolve_destination_path(
    src_path: &Path,
    plan: &EditPlan,
    opts: &OutputOptions,
) -> PathBuf {
    let target_ext = if plan.mode == StripPreset::NuclearPixelReencode {
        plan.nuclear_target_format
            .clone()
            .unwrap_or_else(|| "png".to_string())
    } else {
        src_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png")
            .to_string()
    };

    if opts.overwrite_in_place {
        if plan.mode == StripPreset::NuclearPixelReencode {
            return src_path.with_extension(&target_ext);
        }
        return src_path.to_path_buf();
    }

    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let suffix = if opts.suffix.trim().is_empty() && opts.output_dir.is_none() {
        "_clean"
    } else {
        opts.suffix.as_str()
    };
    let out_name = format!("{stem}{suffix}.{target_ext}");

    if let Some(ref dir) = opts.output_dir {
        let dir_path = Path::new(dir);
        let candidate = dir_path.join(&out_name);
        if candidate == src_path {
            return dir_path.join(format!("{stem}_clean.{target_ext}"));
        }
        return candidate;
    }

    let parent = src_path.parent().unwrap_or_else(|| Path::new("."));
    let candidate = parent.join(&out_name);
    if candidate == src_path {
        parent.join(format!("{stem}_clean.{target_ext}"))
    } else {
        candidate
    }
}

pub fn run_batch(
    app: Option<&AppHandle>,
    pool: &ExifToolPool,
    files: &[String],
    plan: &EditPlan,
    output_opts: &OutputOptions,
    cancel_flag: &Arc<AtomicBool>,
) -> BatchRunReport {
    cancel_flag.store(false, Ordering::Relaxed);
    let total = files.len();
    let completed = std::sync::atomic::AtomicUsize::new(0);

    let results: Vec<ApplyResult> = files
        .par_iter()
        .map(|raw_path| {
            if cancel_flag.load(Ordering::Relaxed) {
                return ApplyResult {
                    source_path: raw_path.clone(),
                    output_path: String::new(),
                    success: false,
                    before_tag_count: 0,
                    after_tag_count: 0,
                    before_byte_size: 0,
                    after_byte_size: 0,
                    stealth_cleaned: false,
                    ads_cleaned: false,
                    warnings: Vec::new(),
                    error: Some("Cancelled by user".to_string()),
                };
            }

            let res = apply_changes(pool, Path::new(raw_path), plan, output_opts);
            let done = completed.fetch_add(1, Ordering::SeqCst) + 1;

            if let Some(handle) = app {
                let _ = handle.emit(
                    "batch://progress",
                    BatchProgressEvent {
                        completed: done,
                        total,
                        current_file: raw_path.clone(),
                        result: Some(res.clone()),
                    },
                );
            }
            res
        })
        .collect();

    let cancelled = cancel_flag.load(Ordering::Relaxed);
    let succeeded = results.iter().filter(|r| r.success).count();
    let failed = results.len() - succeeded;

    BatchRunReport {
        total,
        succeeded,
        failed,
        cancelled,
        results,
    }
}

fn build_preview_assets(
    pool: &ExifToolPool,
    path: &Path,
    format: &str,
    raw_bytes: &[u8],
    decoded_img: Option<&DynamicImage>,
    tags: &[MetadataTag],
) -> PreviewAssets {
    let can_native = matches!(
        format,
        "PNG" | "JPEG" | "WebP" | "GIF" | "AVIF" | "BMP" | "ICO" | "SVG"
    );

    let (width, height, color_info) = if let Some(img) = decoded_img {
        let (w, h) = img.dimensions();
        (Some(w), Some(h), Some(format!("{:?}", img.color())))
    } else {
        let w = find_u32_tag(tags, "ImageWidth");
        let h = find_u32_tag(tags, "ImageHeight");
        (w, h, None)
    };

    // Always supply an in-memory data URL preview so WebView2 renders reliably
    // without asset:// CSP issues or Windows file-handle locks on overwrite.
    let main_image_data_url = if format == "SVG" && raw_bytes.len() <= 4 * 1024 * 1024 {
        Some(format!("data:image/svg+xml;base64,{}", B64.encode(raw_bytes)))
    } else if format == "GIF" && raw_bytes.len() <= 4 * 1024 * 1024 {
        Some(format!("data:image/gif;base64,{}", B64.encode(raw_bytes)))
    } else if let Some(img) = decoded_img {
        encode_preview_png(img, 720)
    } else {
        pool.extract_binary_data_url(path, "PreviewImage")
            .or_else(|| pool.extract_binary_data_url(path, "JpgFromRaw"))
            .map(|(url, _, _)| url)
    };

    // Check for embedded Exif ThumbnailImage leak
    let has_thumb_tag = tags.iter().any(|t| t.tag_key == "ThumbnailImage");
    let (embedded_thumbnail_data_url, thumbnail_width, thumbnail_height) = if has_thumb_tag {
        pool.extract_binary_data_url(path, "ThumbnailImage")
            .map(|(u, tw, th)| (Some(u), tw, th))
            .unwrap_or((None, None, None))
    } else {
        (None, None, None)
    };

    let (thumbnail_aspect_mismatch, thumbnail_warning) =
        match (width, height, thumbnail_width, thumbnail_height) {
            (Some(mw), Some(mh), Some(tw), Some(th)) if mw > 0 && mh > 0 && tw > 0 && th > 0 => {
                let main_ar = mw as f64 / mh as f64;
                let thumb_ar = tw as f64 / th as f64;
                let diff = ((main_ar - thumb_ar) / main_ar).abs();
                if diff > 0.06 {
                    (
                        true,
                        Some(format!(
                            "Embedded EXIF thumbnail ({tw}x{th}) aspect ratio differs from main image ({mw}x{mh}) — may expose uncropped original areas!"
                        )),
                    )
                } else {
                    (false, None)
                }
            }
            _ => (false, None),
        };

    PreviewAssets {
        main_image_data_url,
        can_native_webview_render: can_native,
        width,
        height,
        color_info,
        embedded_thumbnail_data_url,
        thumbnail_width,
        thumbnail_height,
        thumbnail_aspect_mismatch,
        thumbnail_warning,
    }
}

fn encode_preview_png(img: &DynamicImage, max_dim: u32) -> Option<String> {
    let (w, h) = img.dimensions();
    let resized = if w > max_dim || h > max_dim {
        img.thumbnail(max_dim, max_dim)
    } else {
        img.clone()
    };
    let normalized = if resized.color().has_alpha() {
        DynamicImage::ImageRgba8(resized.to_rgba8())
    } else {
        DynamicImage::ImageRgb8(resized.to_rgb8())
    };
    let mut cursor = Cursor::new(Vec::new());
    normalized.write_to(&mut cursor, ImageFormat::Png).ok()?;
    let bytes = cursor.into_inner();
    Some(format!("data:image/png;base64,{}", B64.encode(bytes)))
}

fn find_u32_tag(tags: &[MetadataTag], key: &str) -> Option<u32> {
    tags.iter()
        .find(|t| t.tag_key.eq_ignore_ascii_case(key))
        .and_then(|t| t.raw_value_json.as_u64().or_else(|| t.value.parse().ok()))
        .map(|n| n as u32)
}

fn compute_risk_summary(
    tags: &[MetadataTag],
    ai_rep: &crate::models::AiMetadataReport,
    cont_rep: &crate::models::ContainerReport,
    ntfs: &[NtfsStreamInfo],
) -> RiskSummary {
    let gps_lat = tags
        .iter()
        .find(|t| t.tag_key == "GPSLatitude")
        .map(|t| t.value.clone());
    let gps_lon = tags
        .iter()
        .find(|t| t.tag_key == "GPSLongitude")
        .map(|t| t.value.clone());
    let gps_pos = tags
        .iter()
        .find(|t| t.tag_key == "GPSPosition")
        .map(|t| t.value.clone());
    let gps_coordinates = gps_pos.or_else(|| match (gps_lat, gps_lon) {
        (Some(lat), Some(lon)) => Some(format!("{lat}, {lon}")),
        _ => None,
    });
    let has_gps = gps_coordinates.is_some()
        || tags
            .iter()
            .any(|t| t.group_family1.eq_ignore_ascii_case("gps"));

    let has_device_serial = tags.iter().any(|t| {
        let kl = t.tag_key.to_ascii_lowercase();
        kl.contains("serialnumber") || kl == "imageuniqueid" || kl == "cameraownername"
    });
    let has_embedded_thumbnail = tags.iter().any(|t| t.tag_key == "ThumbnailImage");
    let has_icc_profile = tags.iter().any(|t| t.group_family0 == "ICC_Profile")
        || cont_rep
            .chunks
            .iter()
            .any(|c| c.category == crate::models::ChunkCategory::ColorProfile);

    let total_metadata_tags = tags
        .iter()
        .filter(|t| !crate::exiftool::is_structural_header_tag(&t.group_family0, &t.tag_key))
        .count();
    let writable_tags = tags.iter().filter(|t| t.writable).count();

    RiskSummary {
        has_gps,
        gps_coordinates,
        has_device_serial,
        has_ai_metadata: ai_rep.detected,
        has_c2pa: ai_rep.c2pa.is_some(),
        has_stealth_lsb: ai_rep.stealth_lsb.is_some(),
        has_zone_identifier: ntfs.iter().any(|s| s.stream_name.contains("Zone.Identifier")),
        has_embedded_thumbnail,
        has_trailing_bytes: cont_rep.trailing_bytes.is_some(),
        has_icc_profile,
        total_metadata_tags,
        writable_tags,
    }
}

fn fmt_systime(t: std::time::SystemTime) -> String {
    let dt: DateTime<Utc> = t.into();
    dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn format_to_mime(fmt: &str) -> &'static str {
    match fmt {
        "PNG" => "image/png",
        "JPEG" => "image/jpeg",
        "WebP" => "image/webp",
        "GIF" => "image/gif",
        "AVIF" => "image/avif",
        "HEIC" => "image/heic",
        "SVG" => "image/svg+xml",
        "TIFF" | "DNG" => "image/tiff",
        "BMP" => "image/bmp",
        "PSD" => "image/vnd.adobe.photoshop",
        _ => "application/octet-stream",
    }
}

fn truncate_val(s: &str) -> String {
    if s.len() > 220 {
        format!("{}...", &s[..s.floor_char_boundary(220)])
    } else {
        s.to_string()
    }
}
