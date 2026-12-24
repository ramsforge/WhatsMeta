use crate::containers::{ascii_preview, hex_preview};
use crate::models::{ChunkCategory, ChunkRemovalTarget, ContainerChunk, ContainerReport, TrailingBytesInfo};

#[derive(Debug, Clone)]
struct GifBlock {
    offset: usize,
    len: usize,
    id: String,
    category: ChunkCategory,
    summary: String,
    text_preview: Option<String>,
    removable: bool,
}

fn skip_sub_blocks(data: &[u8], mut pos: usize) -> Option<(usize, Vec<u8>)> {
    let mut collected = Vec::new();
    while pos < data.len() {
        let block_size = data[pos] as usize;
        pos += 1;
        if block_size == 0 {
            return Some((pos, collected));
        }
        if pos + block_size > data.len() {
            return None;
        }
        if collected.len() < 2048 {
            let take = (2048 - collected.len()).min(block_size);
            collected.extend_from_slice(&data[pos..pos + take]);
        }
        pos += block_size;
    }
    None
}

fn parse_gif(data: &[u8]) -> Result<(Vec<GifBlock>, Option<usize>, Vec<String>), String> {
    if data.len() < 13 || (!data.starts_with(b"GIF87a") && !data.starts_with(b"GIF89a")) {
        return Err("Not a valid GIF header".to_string());
    }

    let mut blocks = Vec::new();
    let mut anomalies = Vec::new();

    let packed = data[10];
    let has_gct = (packed & 0x80) != 0;
    let gct_size = if has_gct {
        3usize * (1usize << ((packed & 0x07) + 1))
    } else {
        0
    };

    let header_end = 13 + gct_size;
    if header_end > data.len() {
        return Err("Truncated GIF Global Color Table".to_string());
    }

    blocks.push(GifBlock {
        offset: 0,
        len: header_end,
        id: String::from_utf8_lossy(&data[0..6]).to_string(),
        category: ChunkCategory::Structure,
        summary: format!("GIF Header + Logical Screen + Global Color Table ({gct_size}B)"),
        text_preview: None,
        removable: false,
    });

    let mut pos = header_end;
    let mut trailer_end = None;

    while pos < data.len() {
        match data[pos] {
            0x3B => {
                blocks.push(GifBlock {
                    offset: pos,
                    len: 1,
                    id: "TRAILER".to_string(),
                    category: ChunkCategory::Structure,
                    summary: "GIF Trailer (0x3B)".to_string(),
                    text_preview: None,
                    removable: false,
                });
                trailer_end = Some(pos + 1);
                break;
            }
            0x2C => {
                // Image Descriptor (10 bytes) + optional LCT + LZW min code + sub-blocks
                if pos + 10 > data.len() {
                    anomalies.push("Truncated GIF Image Descriptor".to_string());
                    break;
                }
                let lct_packed = data[pos + 9];
                let lct_size = if (lct_packed & 0x80) != 0 {
                    3usize * (1usize << ((lct_packed & 0x07) + 1))
                } else {
                    0
                };
                let lzw_pos = pos + 10 + lct_size;
                if lzw_pos >= data.len() {
                    anomalies.push("Truncated GIF LZW image block".to_string());
                    break;
                }
                let Some((end, _)) = skip_sub_blocks(data, lzw_pos + 1) else {
                    anomalies.push("Truncated GIF image data sub-blocks".to_string());
                    break;
                };
                blocks.push(GifBlock {
                    offset: pos,
                    len: end - pos,
                    id: "IMAGE".to_string(),
                    category: ChunkCategory::Pixel,
                    summary: "GIF Image Frame".to_string(),
                    text_preview: None,
                    removable: false,
                });
                pos = end;
            }
            0x21 => {
                if pos + 2 >= data.len() {
                    anomalies.push("Truncated GIF extension".to_string());
                    break;
                }
                let label = data[pos + 1];
                match label {
                    0xF9 => {
                        if pos + 8 > data.len() {
                            break;
                        }
                        blocks.push(GifBlock {
                            offset: pos,
                            len: 8,
                            id: "GCE".to_string(),
                            category: ChunkCategory::Structure,
                            summary: "Graphic Control Extension (Timing/Transparency)".to_string(),
                            text_preview: None,
                            removable: false,
                        });
                        pos += 8;
                    }
                    0xFE => {
                        let Some((end, preview_bytes)) = skip_sub_blocks(data, pos + 2) else {
                            anomalies.push("Truncated GIF Comment Extension".to_string());
                            break;
                        };
                        let txt = String::from_utf8_lossy(&preview_bytes).to_string();
                        blocks.push(GifBlock {
                            offset: pos,
                            len: end - pos,
                            id: "COMMENT".to_string(),
                            category: ChunkCategory::Metadata,
                            summary: "GIF Comment Extension".to_string(),
                            text_preview: Some(txt),
                            removable: true,
                        });
                        pos = end;
                    }
                    0xFF => {
                        if pos + 3 > data.len() {
                            break;
                        }
                        let app_len = data[pos + 2] as usize;
                        let app_end = pos + 3 + app_len;
                        if app_end > data.len() {
                            break;
                        }
                        let app_id = String::from_utf8_lossy(&data[pos + 3..app_end]).to_string();
                        let Some((end, preview_bytes)) = skip_sub_blocks(data, app_end) else {
                            anomalies.push("Truncated GIF Application Extension".to_string());
                            break;
                        };
                        let is_anim = app_id.starts_with("NETSCAPE") || app_id.starts_with("ANIMEXTS");
                        let txt = if is_anim {
                            None
                        } else {
                            Some(String::from_utf8_lossy(&preview_bytes).to_string())
                        };
                        blocks.push(GifBlock {
                            offset: pos,
                            len: end - pos,
                            id: format!("APP:{app_id}"),
                            category: if is_anim {
                                ChunkCategory::Structure
                            } else {
                                ChunkCategory::Metadata
                            },
                            summary: if is_anim {
                                format!("GIF Animation Extension ({app_id})")
                            } else {
                                format!("GIF Application Metadata ({app_id})")
                            },
                            text_preview: txt,
                            removable: !is_anim,
                        });
                        pos = end;
                    }
                    0x01 => {
                        if pos + 15 > data.len() {
                            break;
                        }
                        let header_len = data[pos + 2] as usize;
                        let Some((end, preview_bytes)) = skip_sub_blocks(data, pos + 3 + header_len) else {
                            break;
                        };
                        blocks.push(GifBlock {
                            offset: pos,
                            len: end - pos,
                            id: "PLAINTEXT".to_string(),
                            category: ChunkCategory::Metadata,
                            summary: "Plain Text Extension".to_string(),
                            text_preview: Some(String::from_utf8_lossy(&preview_bytes).to_string()),
                            removable: true,
                        });
                        pos = end;
                    }
                    other => {
                        let Some((end, _)) = skip_sub_blocks(data, pos + 2) else {
                            break;
                        };
                        blocks.push(GifBlock {
                            offset: pos,
                            len: end - pos,
                            id: format!("EXT_{other:02X}"),
                            category: ChunkCategory::Unknown,
                            summary: format!("Unknown GIF Extension 0x{other:02X}"),
                            text_preview: None,
                            removable: true,
                        });
                        pos = end;
                    }
                }
            }
            _ => {
                anomalies.push(format!("Unexpected GIF block byte 0x{:02X} at {pos:#X}", data[pos]));
                break;
            }
        }
    }

    Ok((blocks, trailer_end, anomalies))
}

pub fn inspect(data: &[u8]) -> ContainerReport {
    let Ok((blocks, trailer_end, mut anomalies)) = parse_gif(data) else {
        return ContainerReport {
            format: "GIF".to_string(),
            file_size: data.len() as u64,
            chunks: Vec::new(),
            trailing_bytes: None,
            anomalies: vec!["Invalid GIF container".to_string()],
            supports_native_surgical_strip: false,
        };
    };

    let chunks = blocks
        .iter()
        .enumerate()
        .map(|(index, b)| ContainerChunk {
            index,
            id: b.id.clone(),
            category: b.category.clone(),
            offset: b.offset as u64,
            length: b.len as u64,
            summary: b.summary.clone(),
            text_preview: b.text_preview.clone(),
            raw_preview_hex: hex_preview(&data[b.offset..(b.offset + b.len).min(data.len())], 32),
            removable: b.removable,
        })
        .collect();

    let trailing_bytes = trailer_end.and_then(|end| {
        if end < data.len() {
            let tail = &data[end..];
            anomalies.push(format!("{} trailing byte(s) after GIF trailer", tail.len()));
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
        format: "GIF".to_string(),
        file_size: data.len() as u64,
        chunks,
        trailing_bytes,
        anomalies,
        supports_native_surgical_strip: true,
    }
}

pub fn strip_lossless(data: &[u8], strip_trailing: bool) -> Result<Vec<u8>, String> {
    let (blocks, trailer_end, _) = parse_gif(data)?;
    let mut out = Vec::with_capacity(data.len());
    for b in &blocks {
        if !b.removable {
            out.extend_from_slice(&data[b.offset..b.offset + b.len]);
        }
    }
    if !strip_trailing {
        if let Some(end) = trailer_end {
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
    let (blocks, trailer_end, _) = parse_gif(data)?;
    let mut out = Vec::with_capacity(data.len());
    for (idx, b) in blocks.iter().enumerate() {
        let targeted = targets
            .iter()
            .any(|t| t.index == idx && t.offset == b.offset as u64);
        if !(targeted && b.removable) {
            out.extend_from_slice(&data[b.offset..b.offset + b.len]);
        }
    }
    if !strip_trailing {
        if let Some(end) = trailer_end {
            if end < data.len() {
                out.extend_from_slice(&data[end..]);
            }
        }
    }
    Ok(out)
}
