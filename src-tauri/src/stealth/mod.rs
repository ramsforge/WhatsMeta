use std::io::Read;
use std::path::Path;

use flate2::read::{GzDecoder, ZlibDecoder};
use image::{DynamicImage, GenericImageView, ImageFormat, RgbaImage};
use serde_json::Value;

use crate::models::StealthLsbReport;

const MAGIC_RAW: &[u8] = b"stealth_pnginfo";
const MAGIC_COMP: &[u8] = b"stealth_pngcomp";

pub fn scan_file(path: &Path) -> Option<StealthLsbReport> {
    let img = image::open(path).ok()?;
    scan_image(&img)
}

pub fn scan_image(img: &DynamicImage) -> Option<StealthLsbReport> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || (w as usize) * (h as usize) < 200 {
        return None;
    }

    // Try Alpha channel LSB first (most common: NovelAI / A1111 stealth_pnginfo)
    if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        if let Some(report) = try_decode_bitstream(w, h, "alpha", |x, y| {
            let p = rgba.get_pixel(x, y);
            [p[3] & 1]
        }) {
            return Some(report);
        }
    }

    // Try RGB 3-bit-per-pixel LSB mode
    let rgb = img.to_rgb8();
    try_decode_bitstream(w, h, "rgb", |x, y| {
        let p = rgb.get_pixel(x, y);
        [p[0] & 1, p[1] & 1, p[2] & 1]
    })
}

fn try_decode_bitstream<const N: usize, F>(
    width: u32,
    height: u32,
    mode: &str,
    mut pixel_bits: F,
) -> Option<StealthLsbReport>
where
    F: FnMut(u32, u32) -> [u8; N],
{
    // Read header: 15 bytes magic (120 bits) + 4 bytes big-endian bit length (32 bits) = 152 bits
    let mut bit_stream = ColumnMajorBits::new(width, height, &mut pixel_bits);
    let magic = bit_stream.take_bytes(15)?;
    let compressed = if magic.as_slice() == MAGIC_COMP {
        true
    } else if magic.as_slice() == MAGIC_RAW {
        false
    } else {
        return None;
    };

    let len_bytes = bit_stream.take_bytes(4)?;
    let bit_length = u32::from_be_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]) as usize;

    // Sanity cap: payload cannot exceed remaining pixels * bits_per_pixel or 32 MB
    let max_possible_bits = (width as usize) * (height as usize) * N;
    if bit_length == 0 || bit_length > max_possible_bits || bit_length > 32 * 1024 * 1024 * 8 {
        return None;
    }

    let byte_length = (bit_length + 7) / 8;
    let payload_bytes = bit_stream.take_bytes(byte_length)?;

    let decoded_text = if compressed {
        let mut gz = GzDecoder::new(payload_bytes.as_slice());
        let mut out = String::new();
        if gz.read_to_string(&mut out).is_ok() {
            out
        } else {
            let mut zl = ZlibDecoder::new(payload_bytes.as_slice());
            let mut z_out = String::new();
            zl.read_to_string(&mut z_out).ok()?;
            z_out
        }
    } else {
        String::from_utf8(payload_bytes).ok()?
    };

    let parsed_json = serde_json::from_str::<Value>(&decoded_text).ok();

    Some(StealthLsbReport {
        detected: true,
        mode: mode.to_string(),
        compressed,
        bit_length,
        byte_length,
        decoded_text,
        parsed_json,
    })
}

struct ColumnMajorBits<'a, const N: usize, F: FnMut(u32, u32) -> [u8; N]> {
    width: u32,
    height: u32,
    x: u32,
    y: u32,
    buf: [u8; N],
    buf_idx: usize,
    pixel_bits: &'a mut F,
}

impl<'a, const N: usize, F: FnMut(u32, u32) -> [u8; N]> ColumnMajorBits<'a, N, F> {
    fn new(width: u32, height: u32, pixel_bits: &'a mut F) -> Self {
        Self {
            width,
            height,
            x: 0,
            y: 0,
            buf: [0; N],
            buf_idx: N,
            pixel_bits,
        }
    }

    fn next_bit(&mut self) -> Option<u8> {
        if self.buf_idx >= N {
            if self.x >= self.width {
                return None;
            }
            self.buf = (self.pixel_bits)(self.x, self.y);
            self.buf_idx = 0;
            self.y += 1;
            if self.y >= self.height {
                self.y = 0;
                self.x += 1;
            }
        }
        let bit = self.buf[self.buf_idx];
        self.buf_idx += 1;
        Some(bit)
    }

    fn take_bytes(&mut self, count: usize) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            let mut byte = 0u8;
            for _ in 0..8 {
                let bit = self.next_bit()?;
                byte = (byte << 1) | (bit & 1);
            }
            out.push(byte);
        }
        Some(out)
    }
}

/// Cleans any Stealth PNGInfo LSB payload while preserving visual fidelity:
/// - If alpha values are exclusively {254, 255} (synthetic stealth carrier), restores 254 -> 255.
/// - For true translucent alpha (0..254), clears bit 0 while preserving pure 0 and pure 255 opacity.
/// - If RGB stealth mode was detected, clears LSB bit 0 of RGB channels.
pub fn clean_stealth_lsb(path: &Path, output_path: &Path) -> Result<bool, String> {
    let img = image::open(path).map_err(|e| format!("Failed opening image for stealth clean: {e}"))?;
    let report = scan_image(&img);
    let Some(rep) = report else {
        return Ok(false);
    };

    let format = ImageFormat::from_path(output_path)
        .or_else(|_| ImageFormat::from_path(path))
        .unwrap_or(ImageFormat::Png);

    if rep.mode == "alpha" && img.color().has_alpha() {
        let mut rgba: RgbaImage = img.to_rgba8();
        let all_synthetic_opaque = rgba.pixels().all(|p| p[3] >= 254);
        if all_synthetic_opaque {
            for p in rgba.pixels_mut() {
                p[3] = 255;
            }
        } else {
            for p in rgba.pixels_mut() {
                let a = p[3];
                if a != 0 && a != 255 {
                    p[3] = a & 0xFE;
                }
            }
        }
        DynamicImage::ImageRgba8(rgba)
            .save_with_format(output_path, format)
            .map_err(|e| format!("Failed saving stealth-cleaned image: {e}"))?;
    } else {
        let mut rgba: RgbaImage = img.to_rgba8();
        for p in rgba.pixels_mut() {
            p[0] &= 0xFE;
            p[1] &= 0xFE;
            p[2] &= 0xFE;
        }
        DynamicImage::ImageRgba8(rgba)
            .save_with_format(output_path, format)
            .map_err(|e| format!("Failed saving RGB stealth-cleaned image: {e}"))?;
    }

    // Re-verify post-clean
    if scan_file(output_path).is_some() {
        return Err("Stealth LSB verification detected residual payload after cleaning".to_string());
    }

    Ok(true)
}

/// Helper used by tests to embed a stealth_pnginfo/stealth_pngcomp payload in alpha LSBs.
pub fn encode_alpha_stealth_for_test(img: &DynamicImage, payload: &[u8], compress: bool) -> RgbaImage {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    let mut rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();

    let (magic, data_bytes) = if compress {
        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(payload).unwrap();
        (MAGIC_COMP, enc.finish().unwrap())
    } else {
        (MAGIC_RAW, payload.to_vec())
    };

    let bit_len = (data_bytes.len() * 8) as u32;
    let mut full_bytes = Vec::with_capacity(15 + 4 + data_bytes.len());
    full_bytes.extend_from_slice(magic);
    full_bytes.extend_from_slice(&bit_len.to_be_bytes());
    full_bytes.extend_from_slice(&data_bytes);

    let mut bit_idx = 0usize;
    let total_bits = full_bytes.len() * 8;

    'outer: for x in 0..w {
        for y in 0..h {
            if bit_idx >= total_bits {
                break 'outer;
            }
            let byte = full_bytes[bit_idx / 8];
            let bit = (byte >> (7 - (bit_idx % 8))) & 1;
            let p = rgba.get_pixel_mut(x, y);
            p[3] = (p[3] & 0xFE) | bit;
            bit_idx += 1;
        }
    }

    rgba
}
