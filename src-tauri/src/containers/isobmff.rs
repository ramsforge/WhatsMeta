use crate::containers::hex_preview;
use crate::models::{ChunkCategory, ContainerChunk, ContainerReport};

fn walk_boxes(
    data: &[u8],
    start: usize,
    end: usize,
    prefix: &str,
    depth: usize,
    out: &mut Vec<ContainerChunk>,
    anomalies: &mut Vec<String>,
) {
    if depth > 6 {
        return;
    }
    let mut pos = start;
    while pos + 8 <= end {
        let size32 = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let box_type = String::from_utf8_lossy(&data[pos + 4..pos + 8]).to_string();

        let (header_len, total_size) = if size32 == 1 {
            if pos + 16 > end {
                anomalies.push(format!("Truncated 64-bit box {box_type} at {pos:#X}"));
                break;
            }
            let size64 = u64::from_be_bytes([
                data[pos + 8],
                data[pos + 9],
                data[pos + 10],
                data[pos + 11],
                data[pos + 12],
                data[pos + 13],
                data[pos + 14],
                data[pos + 15],
            ]) as usize;
            (16usize, size64)
        } else if size32 == 0 {
            (8usize, end - pos)
        } else {
            (8usize, size32)
        };

        if total_size < header_len || pos + total_size > end {
            anomalies.push(format!("Invalid ISOBMFF box size {total_size} for {box_type} at {pos:#X}"));
            break;
        }

        let payload_start = pos + header_len;
        let payload_end = pos + total_size;
        let payload = &data[payload_start..payload_end];

        let (category, summary) = match box_type.as_str() {
            "ftyp" | "hdlr" | "iinf" | "iloc" | "iprp" | "ipco" | "pitm" | "iref" | "moov" | "trak" => {
                (ChunkCategory::Structure, format!("ISOBMFF Box ({box_type})"))
            }
            "mdat" => (ChunkCategory::Pixel, "Media Data Box (mdat)".to_string()),
            "colr" => (ChunkCategory::ColorProfile, "Color Information Box (colr/ICC)".to_string()),
            "jumb" | "c2pa" => (ChunkCategory::AiPayload, format!("JUMBF / C2PA Provenance Box ({box_type})")),
            "Exif" | "xml " | "udta" | "uuid" | "mime" | "XMP " => {
                (ChunkCategory::Metadata, format!("Metadata / Extension Box ({box_type})"))
            }
            "meta" => (ChunkCategory::Metadata, "Metadata Container Box (meta)".to_string()),
            _ => (ChunkCategory::Unknown, format!("ISOBMFF Box ({box_type})")),
        };

        let display_id = if prefix.is_empty() {
            box_type.clone()
        } else {
            format!("{prefix}/{box_type}")
        };

        let text_preview = if matches!(box_type.as_str(), "xml " | "mime" | "ftyp") {
            Some(String::from_utf8_lossy(&payload[..payload.len().min(300)]).to_string())
        } else {
            None
        };

        out.push(ContainerChunk {
            index: out.len(),
            id: display_id.clone(),
            category,
            offset: pos as u64,
            length: total_size as u64,
            summary,
            text_preview,
            raw_preview_hex: hex_preview(payload, 24),
            removable: false,
        });

        // Recurse into known container boxes
        if box_type == "meta" && payload.len() >= 4 {
            // `meta` is a FullBox (4 bytes version + flags) unless QuickTime-style
            let child_start = if payload.len() >= 12 && &payload[4..8] == b"hdlr" {
                payload_start + 4
            } else if payload.len() >= 8 && &payload[8..12] == b"hdlr" {
                payload_start + 4
            } else {
                payload_start + 4
            };
            if child_start < payload_end {
                walk_boxes(data, child_start, payload_end, &display_id, depth + 1, out, anomalies);
            }
        } else if matches!(box_type.as_str(), "iprp" | "ipco" | "moov" | "trak" | "udta" | "jumb") {
            walk_boxes(data, payload_start, payload_end, &display_id, depth + 1, out, anomalies);
        }

        pos = payload_end;
    }
}

pub fn inspect(format: &str, data: &[u8]) -> ContainerReport {
    let mut chunks = Vec::new();
    let mut anomalies = Vec::new();

    // Handle JP2 / JXL container signature box if present at byte 0
    let start = if data.len() >= 12 && &data[4..8] == b"jP  " {
        0
    } else {
        0
    };
    walk_boxes(data, start, data.len(), "", 0, &mut chunks, &mut anomalies);

    ContainerReport {
        format: format.to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes: None,
        anomalies,
        supports_native_surgical_strip: false,
    }
}
