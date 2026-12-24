use crate::containers::{ascii_preview, hex_preview};
use crate::models::{ChunkCategory, ChunkRemovalTarget, ContainerChunk, ContainerReport, TrailingBytesInfo};

#[derive(Debug, Clone)]
struct RiffChunk<'a> {
    offset: usize,
    fourcc: [u8; 4],
    payload: &'a [u8],
}

fn parse_riff(data: &[u8]) -> Result<(Vec<RiffChunk<'_>>, usize, Vec<String>), String> {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WEBP" {
        return Err("Not a valid RIFF/WEBP container".to_string());
    }
    let declared_size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let riff_end = (8usize.saturating_add(declared_size)).min(data.len());
    let mut anomalies = Vec::new();
    if 8 + declared_size > data.len() {
        anomalies.push("RIFF header length exceeds actual file length".to_string());
    }

    let mut chunks = Vec::new();
    let mut pos = 12usize;

    while pos + 8 <= riff_end {
        let fourcc: [u8; 4] = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
        let size = u32::from_le_bytes([data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]]) as usize;
        let payload_start = pos + 8;
        let payload_end = payload_start.saturating_add(size);
        if payload_end > data.len() {
            anomalies.push(format!(
                "Truncated WebP chunk {} at {pos:#X}",
                String::from_utf8_lossy(&fourcc)
            ));
            break;
        }
        chunks.push(RiffChunk {
            offset: pos,
            fourcc,
            payload: &data[payload_start..payload_end],
        });
        let padded = size + (size % 2);
        pos = payload_start + padded;
    }

    Ok((chunks, riff_end, anomalies))
}

fn classify_chunk(ch: &RiffChunk<'_>) -> (ChunkCategory, String, Option<String>, bool) {
    let name = std::str::from_utf8(&ch.fourcc).unwrap_or("????");
    match &ch.fourcc {
        b"VP8X" => (ChunkCategory::Structure, "WebP Extended Header Flags (VP8X)".to_string(), None, false),
        b"VP8 " | b"VP8L" | b"ALPH" | b"ANIM" | b"ANMF" => (
            ChunkCategory::Pixel,
            format!("WebP Image / Animation Data ({name})"),
            None,
            false,
        ),
        b"ICCP" => (ChunkCategory::ColorProfile, "Embedded ICC Color Profile".to_string(), None, true),
        b"EXIF" => (ChunkCategory::Metadata, "Embedded EXIF Metadata".to_string(), None, true),
        b"XMP " => {
            let txt = String::from_utf8_lossy(&ch.payload[..ch.payload.len().min(512)]).to_string();
            (ChunkCategory::Metadata, "Embedded XMP Metadata".to_string(), Some(txt), true)
        }
        _ => (ChunkCategory::Unknown, format!("Custom RIFF Chunk ({name})"), None, true),
    }
}

pub fn inspect(data: &[u8]) -> ContainerReport {
    let Ok((chunks, riff_end, mut anomalies)) = parse_riff(data) else {
        return ContainerReport {
            format: "WebP".to_string(),
            file_size: data.len() as u64,
            chunks: Vec::new(),
            trailing_bytes: None,
            anomalies: vec!["Invalid WebP header".to_string()],
            supports_native_surgical_strip: false,
        };
    };

    let list = chunks
        .iter()
        .enumerate()
        .map(|(index, ch)| {
            let (category, summary, text_preview, removable) = classify_chunk(ch);
            ContainerChunk {
                index,
                id: String::from_utf8_lossy(&ch.fourcc).to_string(),
                category,
                offset: ch.offset as u64,
                length: (8 + ch.payload.len() + (ch.payload.len() % 2)) as u64,
                summary,
                text_preview,
                raw_preview_hex: hex_preview(ch.payload, 32),
                removable,
            }
        })
        .collect();

    let trailing_bytes = if riff_end < data.len() {
        let tail = &data[riff_end..];
        anomalies.push(format!("{} trailing byte(s) after WebP RIFF end", tail.len()));
        Some(TrailingBytesInfo {
            offset: riff_end as u64,
            length: tail.len() as u64,
            preview_hex: hex_preview(tail, 48),
            preview_ascii: ascii_preview(tail, 64),
        })
    } else {
        None
    };

    ContainerReport {
        format: "WebP".to_string(),
        file_size: data.len() as u64,
        chunks: list,
        trailing_bytes,
        anomalies,
        supports_native_surgical_strip: true,
    }
}

fn rebuild_webp(
    chunks: &[RiffChunk<'_>],
    keep_mask: &[bool],
    trailing: Option<&[u8]>,
) -> Vec<u8> {
    let has_icc = chunks
        .iter()
        .enumerate()
        .any(|(i, c)| keep_mask[i] && &c.fourcc == b"ICCP");
    let has_exif = chunks
        .iter()
        .enumerate()
        .any(|(i, c)| keep_mask[i] && &c.fourcc == b"EXIF");
    let has_xmp = chunks
        .iter()
        .enumerate()
        .any(|(i, c)| keep_mask[i] && &c.fourcc == b"XMP ");

    let mut body = Vec::new();
    body.extend_from_slice(b"WEBP");

    for (i, ch) in chunks.iter().enumerate() {
        if !keep_mask[i] {
            continue;
        }
        body.extend_from_slice(&ch.fourcc);
        let len = ch.payload.len() as u32;
        body.extend_from_slice(&len.to_le_bytes());

        if &ch.fourcc == b"VP8X" && !ch.payload.is_empty() {
            let mut patched = ch.payload.to_vec();
            let mut flags = patched[0];
            // Clear ICC (0x20), EXIF (0x08), XMP (0x04) bits and set based on remaining chunks
            flags &= !(0x20 | 0x08 | 0x04);
            if has_icc {
                flags |= 0x20;
            }
            if has_exif {
                flags |= 0x08;
            }
            if has_xmp {
                flags |= 0x04;
            }
            patched[0] = flags;
            body.extend_from_slice(&patched);
        } else {
            body.extend_from_slice(ch.payload);
        }

        if ch.payload.len() % 2 == 1 {
            body.push(0);
        }
    }

    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    if let Some(tail) = trailing {
        out.extend_from_slice(tail);
    }
    out
}

pub fn strip_lossless(data: &[u8], keep_icc: bool, strip_trailing: bool) -> Result<Vec<u8>, String> {
    let (chunks, riff_end, _) = parse_riff(data)?;
    let keep_mask: Vec<bool> = chunks
        .iter()
        .map(|ch| {
            let (cat, _, _, removable) = classify_chunk(ch);
            !removable || (keep_icc && cat == ChunkCategory::ColorProfile)
        })
        .collect();
    let tail = if !strip_trailing && riff_end < data.len() {
        Some(&data[riff_end..])
    } else {
        None
    };
    Ok(rebuild_webp(&chunks, &keep_mask, tail))
}

pub fn remove_chunks(
    data: &[u8],
    targets: &[ChunkRemovalTarget],
    strip_trailing: bool,
) -> Result<Vec<u8>, String> {
    let (chunks, riff_end, _) = parse_riff(data)?;
    let keep_mask: Vec<bool> = chunks
        .iter()
        .enumerate()
        .map(|(idx, ch)| {
            let (_, _, _, removable) = classify_chunk(ch);
            let targeted = targets
                .iter()
                .any(|t| t.index == idx && t.offset == ch.offset as u64);
            !(targeted && removable)
        })
        .collect();
    let tail = if !strip_trailing && riff_end < data.len() {
        Some(&data[riff_end..])
    } else {
        None
    };
    Ok(rebuild_webp(&chunks, &keep_mask, tail))
}
