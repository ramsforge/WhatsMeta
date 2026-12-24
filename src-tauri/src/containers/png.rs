use std::io::Read;

use crc32fast::Hasher as Crc32;
use flate2::read::ZlibDecoder;

use crate::containers::{ascii_preview, hex_preview};
use crate::models::{
    ChunkCategory, ChunkRemovalTarget, ContainerChunk, ContainerReport, PngTextChunkEdit,
    TrailingBytesInfo,
};

pub const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Debug, Clone)]
struct RawPngChunk<'a> {
    offset: usize,
    chunk_type: [u8; 4],
    data: &'a [u8],
    stored_crc: u32,
    computed_crc: u32,
}

fn parse_chunks(data: &[u8]) -> Result<(Vec<RawPngChunk<'_>>, Option<usize>, Vec<String>), String> {
    if data.len() < 8 || data[..8] != PNG_SIG {
        return Err("Not a valid PNG signature".to_string());
    }

    let mut chunks = Vec::new();
    let mut anomalies = Vec::new();
    let mut pos = 8usize;
    let mut iend_end = None;

    while pos + 12 <= data.len() {
        let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let type_bytes: [u8; 4] = [data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]];
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(len);
        let crc_end = data_end.saturating_add(4);

        if crc_end > data.len() {
            anomalies.push(format!(
                "Truncated PNG chunk {} at offset {pos:#X}",
                String::from_utf8_lossy(&type_bytes)
            ));
            break;
        }

        let chunk_data = &data[data_start..data_end];
        let stored_crc = u32::from_be_bytes([
            data[data_end],
            data[data_end + 1],
            data[data_end + 2],
            data[data_end + 3],
        ]);
        let mut hasher = Crc32::new();
        hasher.update(&type_bytes);
        hasher.update(chunk_data);
        let computed_crc = hasher.finalize();

        if stored_crc != computed_crc {
            anomalies.push(format!(
                "CRC32 mismatch on PNG chunk {} at offset {pos:#X}",
                String::from_utf8_lossy(&type_bytes)
            ));
        }

        chunks.push(RawPngChunk {
            offset: pos,
            chunk_type: type_bytes,
            data: chunk_data,
            stored_crc,
            computed_crc,
        });

        pos = crc_end;
        if &type_bytes == b"IEND" {
            iend_end = Some(pos);
            break;
        }
    }

    Ok((chunks, iend_end, anomalies))
}

fn decode_text_chunk(chunk_type: &[u8; 4], data: &[u8]) -> Option<(String, String)> {
    match chunk_type {
        b"tEXt" => {
            let nul = data.iter().position(|&b| b == 0)?;
            let kw = String::from_utf8_lossy(&data[..nul]).to_string();
            let val = latin1_to_string(&data[nul + 1..]);
            Some((kw, val))
        }
        b"zTXt" => {
            let nul = data.iter().position(|&b| b == 0)?;
            let kw = String::from_utf8_lossy(&data[..nul]).to_string();
            if nul + 2 > data.len() {
                return None;
            }
            let comp_method = data[nul + 1];
            if comp_method != 0 {
                return Some((kw, format!("[Unsupported compression method {comp_method}]")));
            }
            let mut dec = ZlibDecoder::new(&data[nul + 2..]);
            let mut out = Vec::new();
            if dec.read_to_end(&mut out).is_ok() {
                Some((kw, latin1_to_string(&out)))
            } else {
                Some((kw, "[Corrupt zTXt zlib payload]".to_string()))
            }
        }
        b"iTXt" => {
            let nul = data.iter().position(|&b| b == 0)?;
            let kw = String::from_utf8_lossy(&data[..nul]).to_string();
            let mut cursor = nul + 1;
            if cursor + 2 > data.len() {
                return None;
            }
            let comp_flag = data[cursor];
            let _comp_method = data[cursor + 1];
            cursor += 2;
            // language tag (null-terminated)
            let lang_nul = data[cursor..].iter().position(|&b| b == 0)?;
            cursor += lang_nul + 1;
            // translated keyword (null-terminated)
            let trans_nul = data[cursor..].iter().position(|&b| b == 0)?;
            cursor += trans_nul + 1;
            let payload = &data[cursor..];
            if comp_flag == 1 {
                let mut dec = ZlibDecoder::new(payload);
                let mut out = String::new();
                if dec.read_to_string(&mut out).is_ok() {
                    Some((kw, out))
                } else {
                    Some((kw, "[Corrupt iTXt zlib payload]".to_string()))
                }
            } else {
                Some((kw, String::from_utf8_lossy(payload).to_string()))
            }
        }
        _ => None,
    }
}

fn latin1_to_string(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

fn is_ai_keyword(kw: &str) -> bool {
    matches!(
        kw.to_ascii_lowercase().as_str(),
        "parameters"
            | "prompt"
            | "workflow"
            | "invokeai_metadata"
            | "invokeai_workflow"
            | "sd-metadata"
            | "dream"
            | "comment"
            | "description"
            | "software"
            | "source"
    )
}

fn classify_chunk(chunk: &RawPngChunk<'_>) -> (ChunkCategory, String, Option<String>, bool) {
    let name = std::str::from_utf8(&chunk.chunk_type).unwrap_or("????");
    match &chunk.chunk_type {
        b"IHDR" | b"IEND" => (ChunkCategory::Structure, format!("PNG {name} Critical Chunk"), None, false),
        b"PLTE" | b"IDAT" | b"tRNS" | b"acTL" | b"fcTL" | b"fdAT" => (
            ChunkCategory::Pixel,
            format!("PNG {name} Image / Animation Data"),
            None,
            false,
        ),
        b"iCCP" | b"sRGB" | b"gAMA" | b"cHRM" | b"cICP" | b"mDCv" | b"cLLi" => (
            ChunkCategory::ColorProfile,
            format!("PNG {name} Color Profile / Rendering"),
            None,
            true,
        ),
        b"tEXt" | b"zTXt" | b"iTXt" => {
            if let Some((kw, val)) = decode_text_chunk(&chunk.chunk_type, chunk.data) {
                let cat = if is_ai_keyword(&kw) {
                    ChunkCategory::AiPayload
                } else {
                    ChunkCategory::Metadata
                };
                let preview = if val.len() > 600 {
                    format!("{}...", &val[..val.floor_char_boundary(600)])
                } else {
                    val
                };
                (cat, format!("{name} key: \"{kw}\""), Some(preview), true)
            } else {
                (ChunkCategory::Metadata, format!("Malformed {name} Chunk"), None, true)
            }
        }
        b"eXIf" => (ChunkCategory::Metadata, "Embedded EXIF Chunk".to_string(), None, true),
        b"caBX" => (ChunkCategory::AiPayload, "C2PA Content Credentials (caBX / JUMBF)".to_string(), None, true),
        b"pHYs" => (ChunkCategory::Metadata, "Physical Pixel Dimensions (pHYs)".to_string(), None, true),
        b"tIME" => (ChunkCategory::Metadata, "Last Modification Timestamp (tIME)".to_string(), None, true),
        b"bKGD" | b"sBIT" | b"hIST" | b"sPLT" => (
            ChunkCategory::Metadata,
            format!("Ancillary Rendering Hint ({name})"),
            None,
            true,
        ),
        _ => (ChunkCategory::Unknown, format!("Custom / Unknown Chunk ({name})"), None, true),
    }
}

pub fn extract_all_text_chunks(data: &[u8]) -> Vec<(String, String, String)> {
    let Ok((chunks, _, _)) = parse_chunks(data) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ch in chunks {
        if let Some((kw, val)) = decode_text_chunk(&ch.chunk_type, ch.data) {
            let ty = String::from_utf8_lossy(&ch.chunk_type).to_string();
            out.push((ty, kw, val));
        }
    }
    out
}

pub fn inspect(data: &[u8]) -> ContainerReport {
    let Ok((chunks, iend_end, mut anomalies)) = parse_chunks(data) else {
        return ContainerReport {
            format: "PNG".to_string(),
            file_size: data.len() as u64,
            chunks: Vec::new(),
            trailing_bytes: None,
            anomalies: vec!["Invalid PNG header".to_string()],
            supports_native_surgical_strip: false,
        };
    };

    let list = chunks
        .iter()
        .enumerate()
        .map(|(index, ch)| {
            let (category, mut summary, text_preview, removable) = classify_chunk(ch);
            if ch.stored_crc != ch.computed_crc {
                summary.push_str(" [BAD CRC]");
            }
            ContainerChunk {
                index,
                id: String::from_utf8_lossy(&ch.chunk_type).to_string(),
                category,
                offset: ch.offset as u64,
                length: (12 + ch.data.len()) as u64,
                summary,
                text_preview,
                raw_preview_hex: hex_preview(ch.data, 32),
                removable,
            }
        })
        .collect();

    let trailing_bytes = iend_end.and_then(|end| {
        if end < data.len() {
            let tail = &data[end..];
            anomalies.push(format!(
                "{} trailing byte(s) found after PNG IEND",
                tail.len()
            ));
            Some(TrailingBytesInfo {
                offset: end as u64,
                length: tail.len() as u64,
                preview_hex: hex_preview(tail, 48),
                preview_ascii: ascii_preview(tail, 64),
            })
        } else {
            None
        }
    });

    ContainerReport {
        format: "PNG".to_string(),
        file_size: data.len() as u64,
        chunks: list,
        trailing_bytes,
        anomalies,
        supports_native_surgical_strip: true,
    }
}

fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], payload: &[u8]) {
    let len = payload.len() as u32;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(payload);
    let mut hasher = Crc32::new();
    hasher.update(chunk_type);
    hasher.update(payload);
    out.extend_from_slice(&hasher.finalize().to_be_bytes());
}

fn build_text_chunk_payload(keyword: &str, text: &str) -> ([u8; 4], Vec<u8>) {
    if text.is_ascii() && keyword.is_ascii() {
        let mut buf = Vec::with_capacity(keyword.len() + 1 + text.len());
        buf.extend_from_slice(keyword.as_bytes());
        buf.push(0);
        buf.extend_from_slice(text.as_bytes());
        (*b"tEXt", buf)
    } else {
        // Use iTXt for full UTF-8 preservation
        let mut buf = Vec::with_capacity(keyword.len() + 5 + text.len());
        buf.extend_from_slice(keyword.as_bytes());
        buf.push(0); // null separator
        buf.push(0); // compression flag = uncompressed
        buf.push(0); // compression method
        buf.push(0); // empty language tag
        buf.push(0); // empty translated keyword
        buf.extend_from_slice(text.as_bytes());
        (*b"iTXt", buf)
    }
}

pub fn strip_lossless(data: &[u8], keep_icc: bool, strip_trailing: bool) -> Result<Vec<u8>, String> {
    let (chunks, iend_end, _) = parse_chunks(data)?;
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&PNG_SIG);

    for ch in &chunks {
        let (cat, _, _, removable) = classify_chunk(ch);
        let keep = !removable || (keep_icc && cat == ChunkCategory::ColorProfile);
        if keep {
            write_chunk(&mut out, &ch.chunk_type, ch.data);
        }
    }

    if !strip_trailing {
        if let Some(end) = iend_end {
            if end < data.len() {
                out.extend_from_slice(&data[end..]);
            }
        }
    }
    Ok(out)
}

pub fn remove_chunks(
    data: &[u8],
    targets: &[ChunkRemovalTarget],
    strip_trailing: bool,
) -> Result<Vec<u8>, String> {
    let (chunks, iend_end, _) = parse_chunks(data)?;
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&PNG_SIG);

    for (idx, ch) in chunks.iter().enumerate() {
        let (_, _, _, removable) = classify_chunk(ch);
        let targeted = targets
            .iter()
            .any(|t| t.index == idx && t.offset == ch.offset as u64);
        if !(targeted && removable) {
            write_chunk(&mut out, &ch.chunk_type, ch.data);
        }
    }

    if !strip_trailing {
        if let Some(end) = iend_end {
            if end < data.len() {
                out.extend_from_slice(&data[end..]);
            }
        }
    }
    Ok(out)
}

pub fn edit_text_chunks(data: &[u8], edits: &[PngTextChunkEdit]) -> Result<Vec<u8>, String> {
    if edits.is_empty() {
        return Ok(data.to_vec());
    }
    let (chunks, iend_end, _) = parse_chunks(data)?;
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&PNG_SIG);

    let mut applied_keywords = std::collections::HashSet::new();

    for ch in &chunks {
        if let Some((kw, _)) = decode_text_chunk(&ch.chunk_type, ch.data) {
            if let Some(edit) = edits.iter().rev().find(|e| e.keyword == kw) {
                applied_keywords.insert(kw.clone());
                if !edit.is_delete {
                    if let Some(ref new_text) = edit.text {
                        let (ty, payload) = build_text_chunk_payload(&edit.keyword, new_text);
                        write_chunk(&mut out, &ty, &payload);
                    }
                }
                continue;
            }
        }
        write_chunk(&mut out, &ch.chunk_type, ch.data);

        // Insert newly created chunks right after IHDR
        if &ch.chunk_type == b"IHDR" {
            for edit in edits {
                if !edit.is_delete && !applied_keywords.contains(&edit.keyword) {
                    let already_exists = chunks.iter().any(|c| {
                        decode_text_chunk(&c.chunk_type, c.data)
                            .map(|(k, _)| k == edit.keyword)
                            .unwrap_or(false)
                    });
                    if !already_exists {
                        if let Some(ref new_text) = edit.text {
                            let (ty, payload) = build_text_chunk_payload(&edit.keyword, new_text);
                            write_chunk(&mut out, &ty, &payload);
                            applied_keywords.insert(edit.keyword.clone());
                        }
                    }
                }
            }
        }
    }

    if let Some(end) = iend_end {
        if end < data.len() {
            out.extend_from_slice(&data[end..]);
        }
    }
    Ok(out)
}

/// Copies all ancillary (non-critical, non-APNG) chunks from `original_png` onto `reencoded_png`,
/// preserving color profiles and non-pixel chunks across pixel-level cleaning passes.
pub fn transplant_ancillary_chunks(original_png: &[u8], reencoded_png: &[u8]) -> Result<Vec<u8>, String> {
    let (orig_chunks, _, _) = parse_chunks(original_png)?;
    let (new_chunks, _, _) = parse_chunks(reencoded_png)?;

    let mut out = Vec::with_capacity(original_png.len());
    out.extend_from_slice(&PNG_SIG);

    let mut inserted = false;
    for ch in &new_chunks {
        write_chunk(&mut out, &ch.chunk_type, ch.data);
        if &ch.chunk_type == b"IHDR" && !inserted {
            inserted = true;
            for orig in &orig_chunks {
                if !matches!(
                    &orig.chunk_type,
                    b"IHDR" | b"PLTE" | b"IDAT" | b"tRNS" | b"IEND" | b"acTL" | b"fcTL" | b"fdAT"
                ) {
                    write_chunk(&mut out, &orig.chunk_type, orig.data);
                }
            }
        }
    }

    Ok(out)
}
