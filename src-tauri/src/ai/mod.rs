pub mod a1111;
pub mod comfyui;
pub mod providers;

use std::path::Path;

use crate::containers::png as png_container;
use crate::models::{AiMetadataReport, MetadataTag, StealthLsbReport};

pub fn inspect_ai_metadata(
    path: &Path,
    format: &str,
    raw_bytes: &[u8],
    tags: &[MetadataTag],
    stealth_lsb: Option<StealthLsbReport>,
) -> AiMetadataReport {
    let mut text_entries: Vec<(String, String)> = Vec::new();
    let mut source_location = "Metadata".to_string();

    if format == "PNG" {
        let chunks = png_container::extract_all_text_chunks(raw_bytes);
        if !chunks.is_empty() {
            source_location = "PNG Text Chunks".to_string();
        }
        for (_ty, kw, val) in chunks {
            text_entries.push((kw, val));
        }
    }

    // Merge ExifTool string tags so JPEG/WebP/AVIF/TIFF AI metadata is also captured
    let mut iptc_digital_source_type = None;
    for tag in tags {
        let key_l = tag.tag_key.to_ascii_lowercase();
        if key_l == "digitalsourcetype" && !tag.value.trim().is_empty() {
            iptc_digital_source_type = Some(tag.value.clone());
        }
        if matches!(
            key_l.as_str(),
            "parameters"
                | "prompt"
                | "workflow"
                | "usercomment"
                | "imagedescription"
                | "description"
                | "comment"
                | "software"
                | "author"
                | "artist"
                | "title"
                | "source"
                | "make"
                | "model"
                | "creatortool"
                | "invokeai_metadata"
                | "invokeai_workflow"
                | "sd-metadata"
                | "dream"
                | "xpcomment"
                | "credit"
        ) {
            // Avoid duplicating identical PNG chunks already added natively
            let already = text_entries
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case(&tag.tag_key) && v == &tag.value);
            if !already {
                text_entries.push((tag.tag_key.clone(), tag.value.clone()));
            }
        }
    }

    // Check A1111 across `parameters`, `UserComment`, `ImageDescription`, `XPComment`, or Stealth LSB
    let mut a1111 = None;
    for (k, v) in &text_entries {
        if matches!(
            k.to_ascii_lowercase().as_str(),
            "parameters" | "usercomment" | "imagedescription" | "xpcomment" | "comment"
        ) {
            if let Some(parsed) = a1111::parse_a1111(&format!("{source_location} ({k})"), v) {
                a1111 = Some(parsed);
                break;
            }
        }
    }
    if a1111.is_none() {
        if let Some(ref st) = stealth_lsb {
            if let Some(parsed) = a1111::parse_a1111("Stealth LSB", &st.decoded_text) {
                a1111 = Some(parsed);
            } else if let Some(ref obj) = st.parsed_json.as_ref().and_then(|v| v.as_object()) {
                if let Some(p) = obj.get("parameters").and_then(|v| v.as_str()) {
                    a1111 = a1111::parse_a1111("Stealth LSB (JSON)", p);
                }
            }
        }
    }

    // Check ComfyUI across `prompt`/`workflow` chunks, or prefixed Exif tags ("Prompt: {...}", "Workflow: {...}")
    let mut comfy_prompt: Option<String> = None;
    let mut comfy_workflow: Option<String> = None;
    let mut comfy_loc = source_location.clone();
    for (k, v) in &text_entries {
        let kl = k.to_ascii_lowercase();
        if kl == "prompt" && v.trim_start().starts_with('{') {
            comfy_prompt = Some(v.clone());
        } else if kl == "workflow" && v.trim_start().starts_with('{') {
            comfy_workflow = Some(v.clone());
        } else if let Some(rest) = v.trim_start().strip_prefix("Prompt:") {
            if rest.trim_start().starts_with('{') {
                comfy_prompt = Some(rest.trim().to_string());
                comfy_loc = format!("EXIF/XMP ({k})");
            }
        } else if let Some(rest) = v.trim_start().strip_prefix("Workflow:") {
            if rest.trim_start().starts_with('{') {
                comfy_workflow = Some(rest.trim().to_string());
                comfy_loc = format!("EXIF/XMP ({k})");
            }
        }
    }
    let comfyui = comfyui::parse_comfyui(
        &comfy_loc,
        comfy_prompt.as_deref(),
        comfy_workflow.as_deref(),
    );

    let novelai = providers::parse_novelai(&text_entries);
    let invokeai = providers::parse_invokeai(&text_entries);
    let midjourney = providers::parse_midjourney(&text_entries);
    let c2pa = providers::read_c2pa(path);

    let mut generators = Vec::new();
    if a1111.is_some() {
        generators.push("Automatic1111 / Forge".to_string());
    }
    if comfyui.is_some() {
        generators.push("ComfyUI".to_string());
    }
    if novelai.is_some() {
        generators.push("NovelAI".to_string());
    }
    if invokeai.is_some() {
        generators.push("InvokeAI".to_string());
    }
    if midjourney.is_some() {
        generators.push("Midjourney".to_string());
    }
    if let Some(ref c) = c2pa {
        let label = c
            .active_generator
            .as_deref()
            .map(|g| format!("C2PA ({g})"))
            .unwrap_or_else(|| "C2PA Content Credentials".to_string());
        generators.push(label);
    }
    if let Some(ref dst) = iptc_digital_source_type {
        if dst.to_ascii_lowercase().contains("algorithmic") {
            generators.push("IPTC TrainedAlgorithmicMedia".to_string());
        }
    }
    if let Some(ref st) = stealth_lsb {
        generators.push(format!("Stealth LSB ({})", st.mode));
    }

    // Check for Google / Meta / OpenAI textual markers for transparent SynthID/watermark advisory
    let mentions_google_or_meta = text_entries.iter().any(|(_, v)| {
        let l = v.to_ascii_lowercase();
        l.contains("google") || l.contains("imagen") || l.contains("gemini") || l.contains("meta ai")
    }) || c2pa
        .as_ref()
        .and_then(|c| c.active_generator.as_deref())
        .map(|g| {
            let l = g.to_ascii_lowercase();
            l.contains("google") || l.contains("imagen") || l.contains("meta")
        })
        .unwrap_or(false);

    let detected = !generators.is_empty();
    let pixel_watermark_advisory = if mentions_google_or_meta || detected {
        Some(
            "Container metadata, C2PA credentials, and Stealth LSB steganography are 100% removable here. Note: imperceptible frequency-domain watermarks (e.g., Google SynthID) embedded directly in pixel signal values cannot be read as metadata tags; use Nuclear Pixel Re-encode only for containerless pixel output."
                .to_string(),
        )
    } else {
        None
    };

    AiMetadataReport {
        detected,
        generators,
        pixel_watermark_advisory,
        a1111,
        comfyui,
        novelai,
        invokeai,
        midjourney,
        c2pa,
        iptc_digital_source_type,
        stealth_lsb,
    }
}

/// Returns the list of ExifTool writable tag keys to delete when stripping AI metadata only.
pub fn ai_tag_deletion_targets(tags: &[MetadataTag]) -> Vec<String> {
    let mut keys = Vec::new();
    for tag in tags {
        if tag.is_ai_related && tag.writable && !tag.writable_key.is_empty() {
            keys.push(tag.writable_key.clone());
        }
        let kl = tag.tag_key.to_ascii_lowercase();
        if matches!(
            kl.as_str(),
            "parameters"
                | "prompt"
                | "workflow"
                | "invokeai_metadata"
                | "invokeai_workflow"
                | "sd-metadata"
                | "dream"
                | "digitalsourcetype"
        ) {
            keys.push(tag.writable_key.clone());
        }
    }
    // Always also target JUMBF/C2PA group if present
    if tags.iter().any(|t| t.group_family0 == "JUMBF") {
        keys.push("JUMBF:all".to_string());
    }
    keys
}
