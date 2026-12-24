use crate::containers::{ascii_preview, hex_preview};
use crate::models::{ChunkCategory, ContainerChunk, ContainerReport, TrailingBytesInfo};

// ======================== TGA ========================

pub fn inspect_tga(data: &[u8]) -> ContainerReport {
    let mut chunks = Vec::new();
    let anomalies = Vec::new();
    if data.len() < 18 {
        return ContainerReport {
            format: "TGA".to_string(),
            file_size: data.len() as u64,
            chunks,
            trailing_bytes: None,
            anomalies: vec!["Truncated TGA header".to_string()],
            supports_native_surgical_strip: false,
        };
    }

    let id_len = data[0] as usize;
    chunks.push(ContainerChunk {
        index: 0,
        id: "TGA_HEADER".to_string(),
        category: ChunkCategory::Structure,
        offset: 0,
        length: 18,
        summary: format!(
            "TGA Header ({}x{}, {} bpp)",
            u16::from_le_bytes([data[12], data[13]]),
            u16::from_le_bytes([data[14], data[15]]),
            data[16]
        ),
        text_preview: None,
        raw_preview_hex: hex_preview(&data[..18], 18),
        removable: false,
    });

    if id_len > 0 && 18 + id_len <= data.len() {
        let id_slice = &data[18..18 + id_len];
        chunks.push(ContainerChunk {
            index: chunks.len(),
            id: "TGA_IMAGE_ID".to_string(),
            category: ChunkCategory::Metadata,
            offset: 18,
            length: id_len as u64,
            summary: "TGA Image ID Metadata Field".to_string(),
            text_preview: Some(ascii_preview(id_slice, 128)),
            raw_preview_hex: hex_preview(id_slice, 32),
            removable: true,
        });
    }

    if data.len() >= 44 && &data[data.len() - 18..] == b"TRUEVISION-XFILE.\x00" {
        let footer_start = data.len() - 26;
        let ext_offset = u32::from_le_bytes([
            data[footer_start],
            data[footer_start + 1],
            data[footer_start + 2],
            data[footer_start + 3],
        ]) as usize;
        let dev_offset = u32::from_le_bytes([
            data[footer_start + 4],
            data[footer_start + 5],
            data[footer_start + 6],
            data[footer_start + 7],
        ]) as usize;

        if ext_offset > 0 && ext_offset + 495 <= footer_start {
            let ext = &data[ext_offset..ext_offset + 495];
            let author = String::from_utf8_lossy(&ext[2..43]).trim_end_matches('\0').trim().to_string();
            let comments = String::from_utf8_lossy(&ext[43..367]).trim_end_matches('\0').trim().to_string();
            let software = String::from_utf8_lossy(&ext[426..467]).trim_end_matches('\0').trim().to_string();
            let preview = format!("Author: {author} | Software: {software} | Comments: {comments}");
            chunks.push(ContainerChunk {
                index: chunks.len(),
                id: "TGA_EXTENSION".to_string(),
                category: ChunkCategory::Metadata,
                offset: ext_offset as u64,
                length: 495,
                summary: "TGA 2.0 Extension Area (Author/Comments/Software/Date)".to_string(),
                text_preview: Some(preview),
                raw_preview_hex: hex_preview(ext, 32),
                removable: true,
            });
        }

        if dev_offset > 0 && dev_offset < footer_start {
            let dev_end = if ext_offset > dev_offset {
                ext_offset
            } else {
                footer_start
            };
            chunks.push(ContainerChunk {
                index: chunks.len(),
                id: "TGA_DEVELOPER".to_string(),
                category: ChunkCategory::Metadata,
                offset: dev_offset as u64,
                length: (dev_end - dev_offset) as u64,
                summary: "TGA 2.0 Developer Area".to_string(),
                text_preview: None,
                raw_preview_hex: hex_preview(&data[dev_offset..dev_end], 32),
                removable: true,
            });
        }

        chunks.push(ContainerChunk {
            index: chunks.len(),
            id: "TGA_FOOTER".to_string(),
            category: ChunkCategory::Structure,
            offset: footer_start as u64,
            length: 26,
            summary: "TGA 2.0 Footer (TRUEVISION-XFILE.)".to_string(),
            text_preview: None,
            raw_preview_hex: hex_preview(&data[footer_start..], 26),
            removable: false,
        });
    }

    ContainerReport {
        format: "TGA".to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes: None,
        anomalies,
        supports_native_surgical_strip: true,
    }
}

pub fn strip_tga(data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < 18 {
        return Err("Invalid TGA file".to_string());
    }
    let id_len = data[0] as usize;
    let body_start = 18 + id_len;
    if body_start > data.len() {
        return Err("Corrupt TGA image ID length".to_string());
    }

    let mut body_end = data.len();
    if data.len() >= 44 && &data[data.len() - 18..] == b"TRUEVISION-XFILE.\x00" {
        let footer_start = data.len() - 26;
        let ext_offset = u32::from_le_bytes([
            data[footer_start],
            data[footer_start + 1],
            data[footer_start + 2],
            data[footer_start + 3],
        ]) as usize;
        let dev_offset = u32::from_le_bytes([
            data[footer_start + 4],
            data[footer_start + 5],
            data[footer_start + 6],
            data[footer_start + 7],
        ]) as usize;

        let mut earliest = footer_start;
        if ext_offset > body_start && ext_offset < earliest {
            earliest = ext_offset;
        }
        if dev_offset > body_start && dev_offset < earliest {
            earliest = dev_offset;
        }
        body_end = earliest;
    }

    let mut out = Vec::with_capacity(18 + (body_end - body_start));
    out.extend_from_slice(&data[..18]);
    out[0] = 0; // Zero out Image ID length
    out.extend_from_slice(&data[body_start..body_end]);
    Ok(out)
}

// ======================== DDS ========================

pub fn inspect_dds(data: &[u8]) -> ContainerReport {
    let mut chunks = Vec::new();
    if data.len() < 128 || &data[0..4] != b"DDS " {
        return ContainerReport {
            format: "DDS".to_string(),
            file_size: data.len() as u64,
            chunks,
            trailing_bytes: None,
            anomalies: vec!["Invalid DDS header".to_string()],
            supports_native_surgical_strip: false,
        };
    }

    chunks.push(ContainerChunk {
        index: 0,
        id: "DDS_HEADER".to_string(),
        category: ChunkCategory::Structure,
        offset: 0,
        length: 128,
        summary: format!(
            "DirectDraw Surface ({}x{})",
            u32::from_le_bytes([data[16], data[17], data[18], data[19]]),
            u32::from_le_bytes([data[12], data[13], data[14], data[15]])
        ),
        text_preview: None,
        raw_preview_hex: hex_preview(&data[..32], 32),
        removable: false,
    });

    // dwReserved1[11] sits at byte offsets 32..76
    let reserved = &data[32..76];
    if reserved.iter().any(|&b| b != 0) {
        chunks.push(ContainerChunk {
            index: 1,
            id: "dwReserved1".to_string(),
            category: ChunkCategory::Metadata,
            offset: 32,
            length: 44,
            summary: "DDS Header Reserved Slot (often holds NVTT/UVER exporter tags)".to_string(),
            text_preview: Some(ascii_preview(reserved, 44)),
            raw_preview_hex: hex_preview(reserved, 44),
            removable: true,
        });
    }

    let fourcc = &data[84..88];
    let payload_offset = if fourcc == b"DX10" && data.len() >= 148 {
        chunks.push(ContainerChunk {
            index: chunks.len(),
            id: "DX10_HEADER".to_string(),
            category: ChunkCategory::Structure,
            offset: 128,
            length: 20,
            summary: "DDS DX10 Extended Header".to_string(),
            text_preview: None,
            raw_preview_hex: hex_preview(&data[128..148], 20),
            removable: false,
        });
        148
    } else {
        128
    };

    chunks.push(ContainerChunk {
        index: chunks.len(),
        id: "DDS_SURFACE_DATA".to_string(),
        category: ChunkCategory::Pixel,
        offset: payload_offset as u64,
        length: (data.len() - payload_offset) as u64,
        summary: "Texture / Mipmap Payload".to_string(),
        text_preview: None,
        raw_preview_hex: hex_preview(&data[payload_offset..], 24),
        removable: false,
    });

    ContainerReport {
        format: "DDS".to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes: None,
        anomalies: Vec::new(),
        supports_native_surgical_strip: true,
    }
}

pub fn strip_dds(data: &[u8], _strip_trailing: bool) -> Result<Vec<u8>, String> {
    if data.len() < 128 || &data[0..4] != b"DDS " {
        return Err("Invalid DDS header".to_string());
    }
    let mut out = data.to_vec();
    out[32..76].fill(0);
    Ok(out)
}

// ======================== PSD / PSB ========================

pub fn inspect_psd(data: &[u8]) -> ContainerReport {
    let mut chunks = Vec::new();
    let mut anomalies = Vec::new();
    if data.len() < 26 || &data[0..4] != b"8BPS" {
        return ContainerReport {
            format: "PSD".to_string(),
            file_size: data.len() as u64,
            chunks,
            trailing_bytes: None,
            anomalies: vec!["Invalid PSD header".to_string()],
            supports_native_surgical_strip: false,
        };
    }

    let version = u16::from_be_bytes([data[4], data[5]]);
    let is_psb = version == 2;
    let mut pos = 26usize;

    // Color Mode Data
    if pos + 4 > data.len() {
        return ContainerReport {
            format: if is_psb { "PSB" } else { "PSD" }.to_string(),
            file_size: data.len() as u64,
            chunks,
            trailing_bytes: None,
            anomalies,
            supports_native_surgical_strip: false,
        };
    }
    let color_len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
    pos += 4 + color_len;

    if pos + 4 <= data.len() {
        let irb_len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        let irb_end = (pos + irb_len).min(data.len());
        while pos + 12 <= irb_end {
            if &data[pos..pos + 4] != b"8BIM" {
                anomalies.push(format!("Unexpected PSD resource signature at {pos:#X}"));
                break;
            }
            let res_id = u16::from_be_bytes([data[pos + 4], data[pos + 5]]);
            let name_len = data[pos + 6] as usize;
            let name_padded = if (1 + name_len) % 2 == 0 {
                1 + name_len
            } else {
                2 + name_len
            };
            let size_pos = pos + 6 + name_padded;
            if size_pos + 4 > irb_end {
                break;
            }
            let res_size = u32::from_be_bytes([
                data[size_pos],
                data[size_pos + 1],
                data[size_pos + 2],
                data[size_pos + 3],
            ]) as usize;
            let payload_start = size_pos + 4;
            let payload_end = (payload_start + res_size).min(irb_end);
            let padded_size = res_size + (res_size % 2);

            let (cat, desc) = match res_id {
                1028 => (ChunkCategory::Metadata, "IPTC-NAA Record (1028)"),
                1039 => (ChunkCategory::ColorProfile, "ICC Color Profile (1039)"),
                1058 | 1059 => (ChunkCategory::Metadata, "EXIF Metadata (1058/1059)"),
                1060 => (ChunkCategory::Metadata, "XMP Metadata Packet (1060)"),
                1033 | 1036 => (ChunkCategory::Thumbnail, "Embedded Photoshop Thumbnail"),
                1005 => (ChunkCategory::Metadata, "Resolution Info (1005)"),
                1061 => (ChunkCategory::Metadata, "IPTC Digest (1061)"),
                _ => (ChunkCategory::Metadata, "8BIM Image Resource Block"),
            };

            let txt = if res_id == 1060 {
                Some(String::from_utf8_lossy(&data[payload_start..payload_end.min(payload_start + 400)]).to_string())
            } else {
                None
            };

            chunks.push(ContainerChunk {
                index: chunks.len(),
                id: format!("8BIM:{res_id}"),
                category: cat,
                offset: pos as u64,
                length: (payload_start - pos + padded_size) as u64,
                summary: format!("{desc} (ID {res_id})"),
                text_preview: txt,
                raw_preview_hex: hex_preview(&data[payload_start..payload_end], 24),
                removable: false,
            });

            pos = payload_start + padded_size;
        }
    }

    ContainerReport {
        format: if is_psb { "PSB" } else { "PSD" }.to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes: None,
        anomalies,
        supports_native_surgical_strip: false,
    }
}

// ======================== BMP ========================

pub fn inspect_bmp(data: &[u8]) -> ContainerReport {
    let mut chunks = Vec::new();
    let mut anomalies = Vec::new();
    if data.len() < 26 || &data[0..2] != b"BM" {
        return ContainerReport {
            format: "BMP".to_string(),
            file_size: data.len() as u64,
            chunks,
            trailing_bytes: None,
            anomalies: vec!["Invalid BMP header".to_string()],
            supports_native_surgical_strip: false,
        };
    }

    let declared_size = u32::from_le_bytes([data[2], data[3], data[4], data[5]]) as usize;
    let dib_size = u32::from_le_bytes([data[14], data[15], data[16], data[17]]) as usize;
    chunks.push(ContainerChunk {
        index: 0,
        id: "BMP_HEADER".to_string(),
        category: ChunkCategory::Structure,
        offset: 0,
        length: (14 + dib_size).min(data.len()) as u64,
        summary: format!("BMP File Header + DIB Header ({dib_size}B)"),
        text_preview: None,
        raw_preview_hex: hex_preview(&data[..data.len().min(32)], 32),
        removable: false,
    });

    // BITMAPV5HEADER (124 bytes) has bV5ProfileData at offset 14 + 112 = 126
    if dib_size >= 124 && data.len() >= 14 + 124 {
        let prof_offset = u32::from_le_bytes([data[126], data[127], data[128], data[129]]) as usize;
        let prof_size = u32::from_le_bytes([data[130], data[131], data[132], data[133]]) as usize;
        if prof_size > 0 && 14 + prof_offset + prof_size <= data.len() {
            chunks.push(ContainerChunk {
                index: 1,
                id: "BMP_ICC".to_string(),
                category: ChunkCategory::ColorProfile,
                offset: (14 + prof_offset) as u64,
                length: prof_size as u64,
                summary: "Embedded BMP V5 ICC Profile".to_string(),
                text_preview: None,
                raw_preview_hex: hex_preview(&data[14 + prof_offset..14 + prof_offset + prof_size], 24),
                removable: false,
            });
        }
    }

    let trailing_bytes = if declared_size >= 54 && declared_size < data.len() {
        let tail = &data[declared_size..];
        anomalies.push(format!("{} trailing byte(s) after BMP bfSize", tail.len()));
        Some(TrailingBytesInfo {
            offset: declared_size as u64,
            length: tail.len() as u64,
            preview_hex: hex_preview(tail, 48),
            preview_ascii: ascii_preview(tail, 64),
        })
    } else {
        None
    };

    ContainerReport {
        format: "BMP".to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes,
        anomalies,
        supports_native_surgical_strip: true,
    }
}

pub fn strip_bmp(data: &[u8], strip_trailing: bool) -> Result<Vec<u8>, String> {
    if data.len() < 26 || &data[0..2] != b"BM" {
        return Err("Invalid BMP header".to_string());
    }
    let declared_size = u32::from_le_bytes([data[2], data[3], data[4], data[5]]) as usize;
    if strip_trailing && declared_size >= 54 && declared_size < data.len() {
        Ok(data[..declared_size].to_vec())
    } else {
        Ok(data.to_vec())
    }
}

// ======================== OpenEXR ========================

pub fn inspect_exr(data: &[u8]) -> ContainerReport {
    let mut chunks = Vec::new();
    let mut anomalies = Vec::new();
    if data.len() < 8 || &data[0..4] != &[0x76, 0x2F, 0x31, 0x01] {
        return ContainerReport {
            format: "EXR".to_string(),
            file_size: data.len() as u64,
            chunks,
            trailing_bytes: None,
            anomalies: vec!["Invalid OpenEXR magic".to_string()],
            supports_native_surgical_strip: false,
        };
    }

    let mut pos = 8usize;
    while pos < data.len() {
        if data[pos] == 0 {
            break;
        }
        let Some(name_end) = data[pos..].iter().position(|&b| b == 0) else {
            anomalies.push("Truncated EXR attribute name".to_string());
            break;
        };
        let attr_name = String::from_utf8_lossy(&data[pos..pos + name_end]).to_string();
        let type_start = pos + name_end + 1;
        let Some(type_end) = data[type_start..].iter().position(|&b| b == 0) else {
            break;
        };
        let attr_type = String::from_utf8_lossy(&data[type_start..type_start + type_end]).to_string();
        let size_pos = type_start + type_end + 1;
        if size_pos + 4 > data.len() {
            break;
        }
        let val_len = u32::from_le_bytes([
            data[size_pos],
            data[size_pos + 1],
            data[size_pos + 2],
            data[size_pos + 3],
        ]) as usize;
        let val_start = size_pos + 4;
        let val_end = val_start.saturating_add(val_len);
        if val_end > data.len() {
            anomalies.push(format!("Truncated EXR attribute {attr_name}"));
            break;
        }

        let val_bytes = &data[val_start..val_end];
        let is_core = matches!(
            attr_name.as_str(),
            "channels" | "compression" | "dataWindow" | "displayWindow" | "lineOrder" | "pixelAspectRatio" | "screenWindowCenter" | "screenWindowWidth"
        );
        let text_preview = if attr_type == "string" {
            Some(String::from_utf8_lossy(val_bytes).to_string())
        } else {
            None
        };

        chunks.push(ContainerChunk {
            index: chunks.len(),
            id: attr_name.clone(),
            category: if is_core {
                ChunkCategory::Structure
            } else {
                ChunkCategory::Metadata
            },
            offset: pos as u64,
            length: (val_end - pos) as u64,
            summary: format!("EXR Header Attribute ({attr_type})"),
            text_preview,
            raw_preview_hex: hex_preview(val_bytes, 24),
            removable: false,
        });

        pos = val_end;
    }

    ContainerReport {
        format: "EXR".to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes: None,
        anomalies,
        supports_native_surgical_strip: false,
    }
}
