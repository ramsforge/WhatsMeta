pub mod gif;
pub mod isobmff;
pub mod jpeg;
pub mod png;
pub mod svg;
pub mod tga_dds_psd_bmp_exr;
pub mod webp;

use crate::models::{ChunkRemovalTarget, ContainerReport, PngTextChunkEdit};

pub fn hex_preview(data: &[u8], max_bytes: usize) -> String {
    let slice = &data[..data.len().min(max_bytes)];
    slice
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn ascii_preview(data: &[u8], max_bytes: usize) -> String {
    let slice = &data[..data.len().min(max_bytes)];
    slice
        .iter()
        .map(|&b| {
            if (0x20..=0x7E).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect()
}

pub fn detect_format(data: &[u8], ext: &str) -> &'static str {
    let ext_l = ext.trim_start_matches('.').to_ascii_lowercase();
    if data.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return "PNG";
    }
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "JPEG";
    }
    if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        return "WebP";
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return "GIF";
    }
    if data.len() >= 12 && &data[4..8] == b"ftyp" {
        let brand = &data[8..12];
        return match brand {
            b"avif" | b"avis" => "AVIF",
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" => "HEIC",
            b"crx " => "CR3",
            b"jxl " => "JXL",
            _ => "ISOBMFF",
        };
    }
    if data.starts_with(&[0xFF, 0x0A])
        || (data.len() >= 12 && &data[0..12] == b"\x00\x00\x00\x0CJXL \x0D\x0A\x87\x0A")
    {
        return "JXL";
    }
    if data.len() >= 12 && &data[0..12] == b"\x00\x00\x00\x0CjP  \x0D\x0A\x87\x0A" {
        return "JP2";
    }
    if data.starts_with(b"8BPS") {
        return "PSD";
    }
    if data.starts_with(b"DDS ") {
        return "DDS";
    }
    if data.starts_with(&[0x76, 0x2F, 0x31, 0x01]) {
        return "EXR";
    }
    if data.starts_with(b"BM") {
        return "BMP";
    }
    if data.starts_with(&[0x00, 0x00, 0x01, 0x00]) || data.starts_with(&[0x00, 0x00, 0x02, 0x00]) {
        if ext_l == "ico" || ext_l == "cur" {
            return "ICO";
        }
    }
    if data.starts_with(b"II*\x00") || data.starts_with(b"MM\x00*") {
        return match ext_l.as_str() {
            "dng" => "DNG",
            "cr2" => "CR2",
            "nef" => "NEF",
            "arw" => "ARW",
            "orf" => "ORF",
            "rw2" => "RW2",
            "pef" => "PEF",
            "srw" => "SRW",
            _ => "TIFF",
        };
    }
    if data.len() >= 18 && data.ends_with(b"TRUEVISION-XFILE.\x00") || ext_l == "tga" {
        return "TGA";
    }
    if let Ok(head) = std::str::from_utf8(&data[..data.len().min(512)]) {
        let trimmed = head.trim_start();
        if trimmed.starts_with("<svg")
            || (trimmed.starts_with("<?xml") && head.to_ascii_lowercase().contains("<svg"))
            || ext_l == "svg"
        {
            return "SVG";
        }
    }
    match ext_l.as_str() {
        "raf" => "RAF",
        "rw2" => "RW2",
        "orf" => "ORF",
        _ => "Unknown",
    }
}

pub fn inspect_container(data: &[u8], ext: &str) -> ContainerReport {
    let format = detect_format(data, ext);
    match format {
        "JPEG" => jpeg::inspect(data),
        "PNG" => png::inspect(data),
        "WebP" => webp::inspect(data),
        "GIF" => gif::inspect(data),
        "AVIF" | "HEIC" | "CR3" | "JXL" | "JP2" | "ISOBMFF" => isobmff::inspect(format, data),
        "SVG" => svg::inspect(data),
        "TGA" => tga_dds_psd_bmp_exr::inspect_tga(data),
        "DDS" => tga_dds_psd_bmp_exr::inspect_dds(data),
        "PSD" => tga_dds_psd_bmp_exr::inspect_psd(data),
        "BMP" => tga_dds_psd_bmp_exr::inspect_bmp(data),
        "EXR" => tga_dds_psd_bmp_exr::inspect_exr(data),
        _ => ContainerReport {
            format: format.to_string(),
            file_size: data.len() as u64,
            chunks: Vec::new(),
            trailing_bytes: None,
            anomalies: Vec::new(),
            supports_native_surgical_strip: false,
        },
    }
}

pub fn strip_container_lossless(
    format: &str,
    data: &[u8],
    keep_icc: bool,
    strip_trailing: bool,
) -> Result<Option<Vec<u8>>, String> {
    match format {
        "JPEG" => Ok(Some(jpeg::strip_lossless(data, keep_icc, strip_trailing)?)),
        "PNG" => Ok(Some(png::strip_lossless(data, keep_icc, strip_trailing)?)),
        "WebP" => Ok(Some(webp::strip_lossless(data, keep_icc, strip_trailing)?)),
        "GIF" => Ok(Some(gif::strip_lossless(data, strip_trailing)?)),
        "SVG" => Ok(Some(svg::strip_lossless(data)?)),
        "TGA" => Ok(Some(tga_dds_psd_bmp_exr::strip_tga(data)?)),
        "DDS" => Ok(Some(tga_dds_psd_bmp_exr::strip_dds(data, strip_trailing)?)),
        "BMP" => Ok(Some(tga_dds_psd_bmp_exr::strip_bmp(data, strip_trailing)?)),
        _ => Ok(None),
    }
}

pub fn remove_specific_chunks(
    format: &str,
    data: &[u8],
    targets: &[ChunkRemovalTarget],
    strip_trailing: bool,
) -> Result<Option<Vec<u8>>, String> {
    if targets.is_empty() && !strip_trailing {
        return Ok(None);
    }
    match format {
        "JPEG" => Ok(Some(jpeg::remove_chunks(data, targets, strip_trailing)?)),
        "PNG" => Ok(Some(png::remove_chunks(data, targets, strip_trailing)?)),
        "WebP" => Ok(Some(webp::remove_chunks(data, targets, strip_trailing)?)),
        "GIF" => Ok(Some(gif::remove_chunks(data, targets, strip_trailing)?)),
        "SVG" => Ok(Some(svg::strip_lossless(data)?)),
        "TGA" => Ok(Some(tga_dds_psd_bmp_exr::strip_tga(data)?)),
        "DDS" => Ok(Some(tga_dds_psd_bmp_exr::strip_dds(data, strip_trailing)?)),
        "BMP" => Ok(Some(tga_dds_psd_bmp_exr::strip_bmp(data, strip_trailing)?)),
        _ => Ok(None),
    }
}

pub fn edit_png_text(data: &[u8], edits: &[PngTextChunkEdit]) -> Result<Vec<u8>, String> {
    png::edit_text_chunks(data, edits)
}
