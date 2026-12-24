use std::fs;
use std::io::Write;
use std::path::Path;

use crc32fast::Hasher as Crc32;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use tempfile::TempDir;

use whatsmeta_lib::containers;
use whatsmeta_lib::exiftool::ExifToolPool;
use whatsmeta_lib::models::{EditPlan, OutputOptions, PngTextChunkEdit, StripPreset, TagWriteOp};
use whatsmeta_lib::os_meta;
use whatsmeta_lib::pipeline;
use whatsmeta_lib::stealth;

fn make_png_chunk(chunk_type: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + payload.len());
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(payload);
    let mut crc = Crc32::new();
    crc.update(chunk_type);
    crc.update(payload);
    out.extend_from_slice(&crc.finalize().to_be_bytes());
    out
}

fn inject_png_chunks_before_iend(png_bytes: &[u8], extra_chunks: &[Vec<u8>], trailing: &[u8]) -> Vec<u8> {
    let iend_pos = png_bytes
        .windows(4)
        .rposition(|w| w == b"IEND")
        .map(|p| p - 4)
        .expect("PNG must have IEND");
    let mut out = Vec::new();
    out.extend_from_slice(&png_bytes[..iend_pos]);
    for c in extra_chunks {
        out.extend_from_slice(c);
    }
    out.extend_from_slice(&png_bytes[iend_pos..]);
    out.extend_from_slice(trailing);
    out
}

fn default_out_opts() -> OutputOptions {
    OutputOptions {
        overwrite_in_place: false,
        create_backup: false,
        suffix: "_clean".to_string(),
        output_dir: None,
        preserve_timestamps: false,
    }
}

fn preset_plan(mode: StripPreset, keep_icc: bool) -> EditPlan {
    EditPlan {
        mode,
        tag_updates: Vec::new(),
        chunk_removals: Vec::new(),
        png_text_edits: Vec::new(),
        keep_icc,
        strip_thumbnail: true,
        strip_trailing_bytes: true,
        strip_stealth_lsb: true,
        strip_ntfs_ads: true,
        nuclear_target_format: Some("png".to_string()),
        nuclear_jpeg_quality: Some(95),
    }
}

#[test]
fn test_png_ai_stealth_ztxt_trailing_and_stripping() {
    let dir = TempDir::new().unwrap();
    let pool = ExifToolPool::discover_and_init(None, 1);
    assert!(pool.is_available(), "Bundled ExifTool must be present for tests");

    // 1. Create a 200x200 opaque RGBA image and embed compressed Stealth PNGInfo payload
    let mut base = RgbaImage::new(200, 200);
    for p in base.pixels_mut() {
        *p = Rgba([120, 180, 220, 255]);
    }
    let stealth_payload = br#"{"prompt": "secret stealth prompt", "steps": 28}"#;
    let stealth_rgba = stealth::encode_alpha_stealth_for_test(
        &DynamicImage::ImageRgba8(base),
        stealth_payload,
        true,
    );

    let raw_png_path = dir.path().join("raw.png");
    DynamicImage::ImageRgba8(stealth_rgba)
        .save_with_format(&raw_png_path, ImageFormat::Png)
        .unwrap();
    let base_png = fs::read(&raw_png_path).unwrap();

    // 2. Inject A1111 tEXt, ComfyUI prompt/workflow, zTXt, fake iCCP, and trailing EOF bytes
    let a1111_payload = b"parameters\0cyberpunk skyline, neon rain\nNegative prompt: blurry, lowres\nSteps: 30, Sampler: DPM++ 2M, CFG scale: 7, Seed: 424242, Size: 200x200, Model: flux1-dev";
    let mut comfy_prompt = b"prompt\0".to_vec();
    comfy_prompt.extend_from_slice(br#"{"3":{"class_type":"KSampler","inputs":{"seed":999,"steps":20,"cfg":6.5,"sampler_name":"euler","scheduler":"normal","positive":["6",0],"negative":["7",0]}},"4":{"class_type":"CheckpointLoaderSimple","inputs":{"ckpt_name":"sdxl_base.safetensors"}},"6":{"class_type":"CLIPTextEncode","inputs":{"text":"astronaut cat"}},"7":{"class_type":"CLIPTextEncode","inputs":{"text":"bad hands"}}}"#);
    let mut comfy_wf = b"workflow\0".to_vec();
    comfy_wf.extend_from_slice(br#"{"nodes":[{"id":4,"type":"CheckpointLoaderSimple","widgets_values":["sdxl_base.safetensors"]}],"links":[]}"#);

    let mut z_enc = ZlibEncoder::new(Vec::new(), Compression::default());
    z_enc.write_all(b"hidden compressed zTXt payload").unwrap();
    let mut ztxt_payload = b"secret_note\0\x00".to_vec();
    ztxt_payload.extend_from_slice(&z_enc.finish().unwrap());

    // Fake iCCP profile chunk (name "sRGB\0\0" + compressed dummy data)
    let mut icc_enc = ZlibEncoder::new(Vec::new(), Compression::default());
    icc_enc.write_all(b"DUMMY_ICC_PROFILE_BYTES").unwrap();
    let mut iccp_payload = b"MockICC\0\x00".to_vec();
    iccp_payload.extend_from_slice(&icc_enc.finish().unwrap());

    let full_png = inject_png_chunks_before_iend(
        &base_png,
        &[
            make_png_chunk(b"tEXt", a1111_payload),
            make_png_chunk(b"tEXt", &comfy_prompt),
            make_png_chunk(b"tEXt", &comfy_wf),
            make_png_chunk(b"zTXt", &ztxt_payload),
            make_png_chunk(b"iCCP", &iccp_payload),
        ],
        b"HIDDEN_EOF_TAIL",
    );

    let test_png = dir.path().join("ai_test_ünicøde.png");
    fs::write(&test_png, &full_png).unwrap();

    // 3. Inspect and assert everything was found
    let insp = pipeline::inspect_image(&pool, &test_png).unwrap();
    assert_eq!(insp.file.detected_format, "PNG");
    assert!(
        insp.preview
            .main_image_data_url
            .as_deref()
            .map(|u| u.starts_with("data:image/png;base64,"))
            .unwrap_or(false),
        "PNG preview data URL must be populated"
    );
    assert!(insp.ai.detected);
    assert!(insp.ai.a1111.is_some());
    assert_eq!(
        insp.ai.a1111.as_ref().unwrap().positive_prompt,
        "cyberpunk skyline, neon rain"
    );
    assert!(insp.ai.comfyui.is_some());
    assert_eq!(
        insp.ai.comfyui.as_ref().unwrap().extracted_models,
        vec!["sdxl_base.safetensors"]
    );
    assert!(insp.ai.stealth_lsb.is_some());
    assert!(insp
        .ai
        .stealth_lsb
        .as_ref()
        .unwrap()
        .decoded_text
        .contains("secret stealth prompt"));
    assert!(insp.containers.trailing_bytes.is_some());
    assert_eq!(insp.containers.trailing_bytes.as_ref().unwrap().length, 15);

    // 4. Test StripAiOnly (must remove A1111, ComfyUI, Stealth LSB, keep zTXt/iCCP)
    let ai_clean_res = pipeline::apply_changes(
        &pool,
        &test_png,
        &preset_plan(StripPreset::StripAiOnly, true),
        &OutputOptions {
            suffix: "_noai".to_string(),
            ..default_out_opts()
        },
    );
    assert!(ai_clean_res.success, "StripAiOnly failed: {:?}", ai_clean_res.error);
    assert!(ai_clean_res.stealth_cleaned);

    let after_ai = pipeline::inspect_image(&pool, Path::new(&ai_clean_res.output_path)).unwrap();
    assert!(!after_ai.ai.detected, "AI metadata should be completely gone");
    assert!(after_ai.ai.stealth_lsb.is_none(), "Stealth LSB should be wiped");
    // Verify opaque alpha 255 restored
    let clean_img = image::open(&ai_clean_res.output_path).unwrap().to_rgba8();
    assert!(clean_img.pixels().all(|p| p[3] == 255));

    // 5. Test StripAllKeepIcc (must keep iCCP chunk, strip all text chunks, trailing bytes, stealth LSB)
    let strip_icc_res = pipeline::apply_changes(
        &pool,
        &test_png,
        &preset_plan(StripPreset::StripAllKeepIcc, true),
        &default_out_opts(),
    );
    assert!(strip_icc_res.success);
    let after_icc = pipeline::inspect_image(&pool, Path::new(&strip_icc_res.output_path)).unwrap();
    assert!(!after_icc.ai.detected);
    assert!(after_icc.containers.trailing_bytes.is_none());
    assert!(after_icc
        .containers
        .chunks
        .iter()
        .any(|c| c.id == "iCCP"));
    assert!(!after_icc
        .containers
        .chunks
        .iter()
        .any(|c| matches!(c.id.as_str(), "tEXt" | "zTXt" | "iTXt")));

    // 6. Test StripStrictZero (removes iCCP too)
    let strict_res = pipeline::apply_changes(
        &pool,
        &test_png,
        &preset_plan(StripPreset::StripStrictZero, false),
        &OutputOptions {
            suffix: "_zero".to_string(),
            ..default_out_opts()
        },
    );
    assert!(strict_res.success);
    let after_strict = pipeline::inspect_image(&pool, Path::new(&strict_res.output_path)).unwrap();
    assert!(!after_strict
        .containers
        .chunks
        .iter()
        .any(|c| c.id == "iCCP"));
    assert_eq!(after_strict.risk_summary.total_metadata_tags, 0);

    // 7. Test PNG custom text chunk editing
    let edit_res = pipeline::apply_changes(
        &pool,
        &test_png,
        &EditPlan {
            mode: StripPreset::CustomEdits,
            tag_updates: Vec::new(),
            chunk_removals: Vec::new(),
            png_text_edits: vec![PngTextChunkEdit {
                keyword: "parameters".to_string(),
                text: Some("edited prompt only\nNegative prompt: none\nSteps: 12, Sampler: Euler, Seed: 77".to_string()),
                is_delete: false,
            }],
            keep_icc: true,
            strip_thumbnail: false,
            strip_trailing_bytes: false,
            strip_stealth_lsb: false,
            strip_ntfs_ads: false,
            nuclear_target_format: None,
            nuclear_jpeg_quality: None,
        },
        &OutputOptions {
            suffix: "_edited".to_string(),
            ..default_out_opts()
        },
    );
    assert!(edit_res.success);
    let after_edit = pipeline::inspect_image(&pool, Path::new(&edit_res.output_path)).unwrap();
    assert_eq!(
        after_edit.ai.a1111.as_ref().unwrap().positive_prompt,
        "edited prompt only"
    );
}

#[test]
fn test_jpeg_exif_gps_edit_trailing_and_strip() {
    let dir = TempDir::new().unwrap();
    let pool = ExifToolPool::discover_and_init(None, 1);

    let img = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(64, 64, image::Rgb([80, 140, 200])));
    let jpg_path = dir.path().join("photo.jpg");
    img.save_with_format(&jpg_path, ImageFormat::Jpeg).unwrap();

    // Inject EXIF GPS, Artist, Comment via ExifTool
    let warns = pool
        .apply_edits_in_place(
            &jpg_path,
            false,
            true,
            &[],
            &[
                ("IFD0:Artist".to_string(), "Alice Photographer".to_string()),
                ("ExifIFD:UserComment".to_string(), "Line1\nLine2 UTF8 ✨".to_string()),
                ("GPS:GPSLatitude".to_string(), "37.7749".to_string()),
                ("GPS:GPSLatitudeRef".to_string(), "N".to_string()),
                ("GPS:GPSLongitude".to_string(), "122.4194".to_string()),
                ("GPS:GPSLongitudeRef".to_string(), "W".to_string()),
            ],
        )
        .unwrap();
    assert!(warns.is_empty(), "Unexpected warnings: {warns:?}");

    // Append trailing EOF bytes
    let mut jpg_bytes = fs::read(&jpg_path).unwrap();
    jpg_bytes.extend_from_slice(b"SECRET_TRAILER_BYTES");
    fs::write(&jpg_path, &jpg_bytes).unwrap();

    let insp = pipeline::inspect_image(&pool, &jpg_path).unwrap();
    assert!(insp.risk_summary.has_gps);
    assert!(insp.risk_summary.has_trailing_bytes);
    assert!(insp
        .tags
        .iter()
        .any(|t| t.tag_key == "UserComment" && t.value.contains("UTF8 ✨")));

    // Edit Artist tag via CustomEdits
    let edit_res = pipeline::apply_changes(
        &pool,
        &jpg_path,
        &EditPlan {
            mode: StripPreset::CustomEdits,
            tag_updates: vec![TagWriteOp {
                writable_key: "IFD0:Artist".to_string(),
                value: Some("Bob Edited".to_string()),
                is_delete: false,
            }],
            chunk_removals: Vec::new(),
            png_text_edits: Vec::new(),
            keep_icc: true,
            strip_thumbnail: false,
            strip_trailing_bytes: true,
            strip_stealth_lsb: false,
            strip_ntfs_ads: false,
            nuclear_target_format: None,
            nuclear_jpeg_quality: None,
        },
        &OutputOptions {
            suffix: "_edited".to_string(),
            ..default_out_opts()
        },
    );
    assert!(edit_res.success);
    let edited_insp = pipeline::inspect_image(&pool, Path::new(&edit_res.output_path)).unwrap();
    assert!(edited_insp
        .tags
        .iter()
        .any(|t| t.tag_key == "Artist" && t.value == "Bob Edited"));
    assert!(!edited_insp.risk_summary.has_trailing_bytes);

    // Strip all metadata losslessly
    let clean_res = pipeline::apply_changes(
        &pool,
        &jpg_path,
        &preset_plan(StripPreset::StripAllKeepIcc, true),
        &default_out_opts(),
    );
    assert!(clean_res.success);
    let clean_insp = pipeline::inspect_image(&pool, Path::new(&clean_res.output_path)).unwrap();
    assert!(!clean_insp.risk_summary.has_gps);
    assert!(!clean_insp.risk_summary.has_trailing_bytes);
    assert_eq!(clean_insp.risk_summary.total_metadata_tags, 0);
}

#[test]
fn test_svg_tga_dds_gif_webp_and_nuclear_and_ntfs_ads() {
    let dir = TempDir::new().unwrap();
    let pool = ExifToolPool::discover_and_init(None, 1);

    // SVG inspection & lossless strip
    let svg_raw = br#"<?xml version="1.0" encoding="UTF-8"?>
<!-- Created by SecretEditor -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" inkscape:version="1.3" width="100" height="100">
  <title>Secret Title</title>
  <desc>Internal Notes</desc>
  <metadata>Author: John Doe</metadata>
  <rect x="0" y="0" width="100" height="100" fill="red"/>
</svg>"#;
    let svg_rep = containers::inspect_container(svg_raw, "svg");
    assert!(svg_rep.chunks.len() >= 4);
    let svg_clean = containers::strip_container_lossless("SVG", svg_raw, true, true)
        .unwrap()
        .unwrap();
    let svg_clean_str = String::from_utf8(svg_clean).unwrap();
    assert!(!svg_clean_str.contains("SecretEditor"));
    assert!(!svg_clean_str.contains("Secret Title"));
    assert!(!svg_clean_str.contains("Author: John Doe"));
    assert!(!svg_clean_str.contains("inkscape:"));
    assert!(svg_clean_str.contains("<rect"));

    // DDS dwReserved1 inspection & wipe
    let mut dds = vec![0u8; 160];
    dds[0..4].copy_from_slice(b"DDS ");
    dds[4..8].copy_from_slice(&124u32.to_le_bytes());
    dds[12..16].copy_from_slice(&4u32.to_le_bytes());
    dds[16..20].copy_from_slice(&4u32.to_le_bytes());
    dds[32..36].copy_from_slice(b"NVTT");
    let dds_rep = containers::inspect_container(&dds, "dds");
    assert!(dds_rep.chunks.iter().any(|c| c.id == "dwReserved1"));
    let dds_clean = containers::strip_container_lossless("DDS", &dds, true, true)
        .unwrap()
        .unwrap();
    assert_eq!(&dds_clean[32..36], &[0, 0, 0, 0]);

    // TGA Image ID strip
    let mut tga = vec![0u8; 18 + 10 + 16];
    tga[0] = 10; // id length
    tga[2] = 2; // uncompressed true-color
    tga[12..14].copy_from_slice(&2u16.to_le_bytes());
    tga[14..16].copy_from_slice(&2u16.to_le_bytes());
    tga[16] = 32;
    tga[18..28].copy_from_slice(b"TGA_SECRET");
    let tga_rep = containers::inspect_container(&tga, "tga");
    assert!(tga_rep.chunks.iter().any(|c| c.id == "TGA_IMAGE_ID"));
    let tga_clean = containers::strip_container_lossless("TGA", &tga, true, true)
        .unwrap()
        .unwrap();
    assert_eq!(tga_clean[0], 0);
    assert_eq!(tga_clean.len(), 18 + 16);

    // WebP VP8X + EXIF + XMP + ICCP surgical chunk strip
    let webp_path = dir.path().join("sample.webp");
    let img = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(32, 32, image::Rgb([10, 200, 90])));
    img.save_with_format(&webp_path, ImageFormat::WebP).unwrap();
    let _ = pool.apply_edits_in_place(
        &webp_path,
        false,
        true,
        &[],
        &[("XMP-dc:Creator".to_string(), "AI Studio".to_string())],
    );
    let webp_bytes = fs::read(&webp_path).unwrap();
    let webp_rep = containers::inspect_container(&webp_bytes, "webp");
    assert!(webp_rep.chunks.iter().any(|c| c.id == "XMP "));
    let webp_clean = containers::strip_container_lossless("WebP", &webp_bytes, false, true)
        .unwrap()
        .unwrap();
    let webp_clean_rep = containers::inspect_container(&webp_clean, "webp");
    assert!(!webp_clean_rep.chunks.iter().any(|c| c.id == "XMP " || c.id == "EXIF"));

    // Nuclear pixel re-encode on a TGA -> clean PNG
    let tga_file = dir.path().join("skin.tga");
    fs::write(&tga_file, &tga).unwrap();
    let nuc_res = pipeline::apply_changes(
        &pool,
        &tga_file,
        &preset_plan(StripPreset::NuclearPixelReencode, false),
        &default_out_opts(),
    );
    assert!(nuc_res.success, "Nuclear reencode failed: {:?}", nuc_res.error);
    assert!(nuc_res.output_path.ends_with(".png"));
    let nuc_img = image::open(&nuc_res.output_path).unwrap();
    assert_eq!(nuc_img.dimensions(), (2, 2));

    // NTFS Zone.Identifier ADS inspection & strip (Windows only)
    #[cfg(windows)]
    {
        let ads_img = dir.path().join("downloaded.png");
        img.save_with_format(&ads_img, ImageFormat::Png).unwrap();
        let zone_path = format!("{}:Zone.Identifier", ads_img.to_string_lossy());
        fs::write(
            &zone_path,
            "[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://civitai.com/\r\nHostUrl=https://cdn.example.com/img.png\r\n",
        )
        .unwrap();

        let streams = os_meta::inspect_streams(&ads_img);
        assert_eq!(streams.len(), 1);
        assert_eq!(
            streams[0].host_url.as_deref(),
            Some("https://cdn.example.com/img.png")
        );

        let overwrite_res = pipeline::apply_changes(
            &pool,
            &ads_img,
            &preset_plan(StripPreset::StripAllKeepIcc, true),
            &OutputOptions {
                overwrite_in_place: true,
                create_backup: false,
                ..default_out_opts()
            },
        );
        assert!(overwrite_res.success);
        assert!(os_meta::inspect_streams(&ads_img).is_empty());
    }
}

#[test]
fn test_novelai_invokeai_midjourney_gif_and_batch() {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    let dir = TempDir::new().unwrap();
    let pool = ExifToolPool::discover_and_init(None, 2);

    let img = DynamicImage::ImageRgb8(image::RgbImage::from_pixel(40, 40, image::Rgb([50, 90, 140])));
    let base_path = dir.path().join("base.png");
    img.save_with_format(&base_path, ImageFormat::Png).unwrap();
    let base_png = fs::read(&base_path).unwrap();

    // 1. NovelAI PNG
    let mut nai_comment = b"Comment\0".to_vec();
    nai_comment.extend_from_slice(br#"{"steps":28,"sampler":"k_euler","seed":123,"scale":7.0,"uc":"lowres"}"#);
    let nai_png = inject_png_chunks_before_iend(
        &base_png,
        &[
            make_png_chunk(b"tEXt", b"Software\0NovelAI"),
            make_png_chunk(b"tEXt", b"Title\0AI generated image"),
            make_png_chunk(b"tEXt", b"Description\0masterpiece, sunset"),
            make_png_chunk(b"tEXt", &nai_comment),
        ],
        &[],
    );
    let nai_path = dir.path().join("nai.png");
    fs::write(&nai_path, &nai_png).unwrap();
    let nai_insp = pipeline::inspect_image(&pool, &nai_path).unwrap();
    assert!(nai_insp.ai.novelai.is_some());
    assert_eq!(
        nai_insp.ai.novelai.as_ref().unwrap().software.as_deref(),
        Some("NovelAI")
    );
    assert!(nai_insp.ai.novelai.as_ref().unwrap().comment_json.is_some());

    // 2. InvokeAI PNG
    let mut inv_payload = b"invokeai_metadata\0".to_vec();
    inv_payload.extend_from_slice(br#"{"generation_mode":"sdxl_txt2img","positive_prompt":"mountain lake","seed":44}"#);
    let inv_png = inject_png_chunks_before_iend(
        &base_png,
        &[make_png_chunk(b"tEXt", &inv_payload)],
        &[],
    );
    let inv_path = dir.path().join("invoke.png");
    fs::write(&inv_path, &inv_png).unwrap();
    let inv_insp = pipeline::inspect_image(&pool, &inv_path).unwrap();
    assert!(inv_insp.ai.invokeai.is_some());

    // 3. Midjourney PNG
    let mj_png = inject_png_chunks_before_iend(
        &base_png,
        &[
            make_png_chunk(
                b"tEXt",
                b"Description\0futuristic train station --ar 16:9 --v 6.1 Job ID: 12345678-1234-1234-1234-1234567890ab",
            ),
            make_png_chunk(b"tEXt", b"Author\0mj_user"),
        ],
        &[],
    );
    let mj_path = dir.path().join("mj.png");
    fs::write(&mj_path, &mj_png).unwrap();
    let mj_insp = pipeline::inspect_image(&pool, &mj_path).unwrap();
    assert!(mj_insp.ai.midjourney.is_some());
    assert_eq!(
        mj_insp.ai.midjourney.as_ref().unwrap().job_id.as_deref(),
        Some("12345678-1234-1234-1234-1234567890ab")
    );

    // 4. GIF with Comment Extension + trailing bytes
    let gif_path = dir.path().join("anim.gif");
    img.save_with_format(&gif_path, ImageFormat::Gif).unwrap();
    let mut gif_bytes = fs::read(&gif_path).unwrap();
    let trailer_pos = gif_bytes.iter().rposition(|&b| b == 0x3B).unwrap();
    let mut gif_with_comment = Vec::new();
    gif_with_comment.extend_from_slice(&gif_bytes[..trailer_pos]);
    gif_with_comment.extend_from_slice(&[0x21, 0xFE, 11]);
    gif_with_comment.extend_from_slice(b"GIF_SECRET!");
    gif_with_comment.push(0x00);
    gif_with_comment.push(0x3B);
    gif_with_comment.extend_from_slice(b"GIF_TAIL");
    gif_bytes = gif_with_comment;
    fs::write(&gif_path, &gif_bytes).unwrap();

    let gif_rep = containers::inspect_container(&gif_bytes, "gif");
    assert!(gif_rep.chunks.iter().any(|c| c.id == "COMMENT"));
    assert!(gif_rep.trailing_bytes.is_some());

    // 5. Run batch StripAllKeepIcc across all 4 files into a clean output folder
    let batch_out = dir.path().join("batch_clean");
    let cancel = Arc::new(AtomicBool::new(false));
    let report = pipeline::run_batch(
        None,
        &pool,
        &[
            nai_path.to_string_lossy().to_string(),
            inv_path.to_string_lossy().to_string(),
            mj_path.to_string_lossy().to_string(),
            gif_path.to_string_lossy().to_string(),
        ],
        &preset_plan(StripPreset::StripAllKeepIcc, true),
        &OutputOptions {
            output_dir: Some(batch_out.to_string_lossy().to_string()),
            suffix: String::new(),
            ..default_out_opts()
        },
        &cancel,
    );
    assert_eq!(report.total, 4);
    assert_eq!(report.succeeded, 4);
    assert_eq!(report.failed, 0);
    for res in &report.results {
        assert_eq!(res.after_tag_count, 0, "Residual tags in {}", res.output_path);
    }
}
