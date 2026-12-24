use crate::containers::{ascii_preview, hex_preview};
use crate::models::{ChunkCategory, ChunkRemovalTarget, ContainerChunk, ContainerReport, TrailingBytesInfo};

#[derive(Debug, Clone)]
struct JpegSegment {
    marker: u8,
    offset: usize,
    total_len: usize,
    payload_offset: usize,
    payload_len: usize,
}

fn marker_name(m: u8) -> String {
    match m {
        0xD8 => "SOI".to_string(),
        0xD9 => "EOI".to_string(),
        0xDA => "SOS".to_string(),
        0xDB => "DQT".to_string(),
        0xDC => "DNL".to_string(),
        0xDD => "DRI".to_string(),
        0xDE => "DHP".to_string(),
        0xDF => "EXP".to_string(),
        0xC0..=0xC3 => format!("SOF{}", m - 0xC0),
        0xC4 => "DHT".to_string(),
        0xC5..=0xCF => format!("SOF{m:X}"),
        0xD0..=0xD7 => format!("RST{}", m - 0xD0),
        0xE0..=0xEF => format!("APP{}", m - 0xE0),
        0xFE => "COM".to_string(),
        other => format!("FF{other:02X}"),
    }
}

fn classify_segment(marker: u8, payload: &[u8]) -> (ChunkCategory, String, Option<String>, bool) {
    match marker {
        0xD8 | 0xD9 => (ChunkCategory::Structure, "JPEG Boundary".to_string(), None, false),
        0xC0..=0xCF | 0xDB | 0xDD | 0xDA => (
            ChunkCategory::Pixel,
            "Image Frame / Compression Table".to_string(),
            None,
            false,
        ),
        0xE0 => {
            let desc = if payload.starts_with(b"JFIF\0") {
                "JFIF Header"
            } else if payload.starts_with(b"JFXX\0") {
                "JFXX Extension (may contain thumbnail)"
            } else {
                "APP0 Segment"
            };
            (ChunkCategory::Structure, desc.to_string(), None, payload.starts_with(b"JFXX\0"))
        }
        0xE1 => {
            if payload.starts_with(b"Exif\0\0") {
                (ChunkCategory::Metadata, "EXIF / TIFF IFD Metadata".to_string(), None, true)
            } else if payload.starts_with(b"http://ns.adobe.com/xap/1.0/\0") {
                let txt = String::from_utf8_lossy(&payload[29..payload.len().min(541)]).to_string();
                (ChunkCategory::Metadata, "XMP Metadata Packet".to_string(), Some(txt), true)
            } else if payload.starts_with(b"http://ns.adobe.com/xmp/extension/\0") {
                (ChunkCategory::Metadata, "Extended XMP Packet".to_string(), None, true)
            } else {
                (ChunkCategory::Metadata, "APP1 Metadata".to_string(), None, true)
            }
        }
        0xE2 => {
            if payload.starts_with(b"ICC_PROFILE\0") {
                (ChunkCategory::ColorProfile, "ICC Color Profile".to_string(), None, true)
            } else if payload.starts_with(b"MPF\0") {
                (ChunkCategory::Thumbnail, "Multi-Picture Format (MPF)".to_string(), None, true)
            } else {
                (ChunkCategory::Metadata, "APP2 Segment".to_string(), None, true)
            }
        }
        0xEB => {
            if payload.starts_with(b"JP") || payload.windows(4).any(|w| w == b"jumb" || w == b"c2pa") {
                (ChunkCategory::AiPayload, "APP11 JUMBF / C2PA Content Credentials".to_string(), None, true)
            } else {
                (ChunkCategory::Metadata, "APP11 Segment".to_string(), None, true)
            }
        }
        0xEC => (ChunkCategory::Metadata, "APP12 Picture Info / Ducky".to_string(), None, true),
        0xED => (ChunkCategory::Metadata, "APP13 Photoshop 8BIM / IPTC-IIM".to_string(), None, true),
        0xEE => (ChunkCategory::Structure, "APP14 Adobe Color Transform".to_string(), None, false),
        0xE3..=0xEA | 0xEF => (ChunkCategory::Metadata, format!("APP{} Metadata", marker - 0xE0), None, true),
        0xFE => {
            let txt = String::from_utf8_lossy(&payload[..payload.len().min(512)]).to_string();
            (ChunkCategory::Metadata, "JPEG Comment (COM)".to_string(), Some(txt), true)
        }
        _ => (ChunkCategory::Unknown, "Unknown Marker".to_string(), None, true),
    }
}

fn parse_segments(data: &[u8]) -> Result<(Vec<JpegSegment>, Option<usize>, Vec<String>), String> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err("Not a valid JPEG stream (missing SOI)".to_string());
    }

    let mut segments = Vec::new();
    let mut anomalies = Vec::new();
    segments.push(JpegSegment {
        marker: 0xD8,
        offset: 0,
        total_len: 2,
        payload_offset: 2,
        payload_len: 0,
    });

    let mut pos = 2usize;
    let mut eoi_end: Option<usize> = None;

    while pos < data.len() {
        if data[pos] != 0xFF {
            anomalies.push(format!("Unexpected non-marker byte at offset {pos:#X}"));
            break;
        }
        let seg_start = pos;
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;

        if marker == 0x00 {
            continue;
        }
        if marker == 0xD9 {
            segments.push(JpegSegment {
                marker,
                offset: seg_start,
                total_len: pos - seg_start,
                payload_offset: pos,
                payload_len: 0,
            });
            eoi_end = Some(pos);
            break;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 || marker == 0xD8 {
            segments.push(JpegSegment {
                marker,
                offset: seg_start,
                total_len: pos - seg_start,
                payload_offset: pos,
                payload_len: 0,
            });
            continue;
        }

        if pos + 2 > data.len() {
            anomalies.push(format!("Truncated JPEG segment {marker:02X} at {seg_start:#X}"));
            break;
        }
        let seg_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > data.len() {
            anomalies.push(format!("Invalid JPEG segment length ({seg_len}) at {seg_start:#X}"));
            break;
        }

        let payload_offset = pos + 2;
        let payload_len = seg_len - 2;
        let header_end = pos + seg_len;

        if marker == 0xDA {
            // SOS: scan entropy-coded data until unescaped marker != RST0..7 and != 0x00
            let mut scan_pos = header_end;
            let mut found_next_marker = None;
            while scan_pos + 1 < data.len() {
                if data[scan_pos] == 0xFF {
                    let next = data[scan_pos + 1];
                    if next == 0x00 || (0xD0..=0xD7).contains(&next) || next == 0xFF {
                        scan_pos += 1;
                        continue;
                    }
                    found_next_marker = Some(scan_pos);
                    break;
                }
                scan_pos += 1;
            }
            let scan_end = found_next_marker.unwrap_or(data.len());
            segments.push(JpegSegment {
                marker,
                offset: seg_start,
                total_len: scan_end - seg_start,
                payload_offset,
                payload_len,
            });
            pos = scan_end;
            continue;
        }

        segments.push(JpegSegment {
            marker,
            offset: seg_start,
            total_len: header_end - seg_start,
            payload_offset,
            payload_len,
        });
        pos = header_end;
    }

    Ok((segments, eoi_end, anomalies))
}

pub fn inspect(data: &[u8]) -> ContainerReport {
    let Ok((segments, eoi_end, mut anomalies)) = parse_segments(data) else {
        return ContainerReport {
            format: "JPEG".to_string(),
            file_size: data.len() as u64,
            chunks: Vec::new(),
            trailing_bytes: None,
            anomalies: vec!["Failed to parse JPEG marker structure".to_string()],
            supports_native_surgical_strip: false,
        };
    };

    let chunks = segments
        .iter()
        .enumerate()
        .map(|(index, seg)| {
            let payload_end = (seg.payload_offset + seg.payload_len).min(data.len());
            let payload = &data[seg.payload_offset.min(data.len())..payload_end];
            let (category, summary, text_preview, removable) = classify_segment(seg.marker, payload);
            ContainerChunk {
                index,
                id: marker_name(seg.marker),
                category,
                offset: seg.offset as u64,
                length: seg.total_len as u64,
                summary,
                text_preview,
                raw_preview_hex: hex_preview(payload, 32),
                removable,
            }
        })
        .collect();

    let trailing_bytes = eoi_end.and_then(|end| {
        if end < data.len() {
            let tail = &data[end..];
            anomalies.push(format!(
                "{} trailing byte(s) found after JPEG EOI (FFD9)",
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
        format: "JPEG".to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes,
        anomalies,
        supports_native_surgical_strip: true,
    }
}

pub fn strip_lossless(data: &[u8], keep_icc: bool, strip_trailing: bool) -> Result<Vec<u8>, String> {
    let (segments, eoi_end, _) = parse_segments(data)?;
    let mut out = Vec::with_capacity(data.len());

    for seg in &segments {
        let payload = &data[seg.payload_offset..(seg.payload_offset + seg.payload_len).min(data.len())];
        let (cat, _, _, removable) = classify_segment(seg.marker, payload);
        let should_keep = if !removable {
            true
        } else if keep_icc && cat == ChunkCategory::ColorProfile {
            true
        } else {
            false
        };

        if should_keep {
            out.extend_from_slice(&data[seg.offset..seg.offset + seg.total_len]);
        }
    }

    if !strip_trailing {
        if let Some(end) = eoi_end {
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
    let (segments, eoi_end, _) = parse_segments(data)?;
    let mut out = Vec::with_capacity(data.len());

    for (idx, seg) in segments.iter().enumerate() {
        let payload = &data[seg.payload_offset..(seg.payload_offset + seg.payload_len).min(data.len())];
        let (_, _, _, removable) = classify_segment(seg.marker, payload);
        let targeted = targets
            .iter()
            .any(|t| t.index == idx && t.offset == seg.offset as u64);

        if !(targeted && removable) {
            out.extend_from_slice(&data[seg.offset..seg.offset + seg.total_len]);
        }
    }

    if !strip_trailing {
        if let Some(end) = eoi_end {
            if end < data.len() {
                out.extend_from_slice(&data[end..]);
            }
        }
    }
    Ok(out)
}
