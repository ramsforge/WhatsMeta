use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    None,
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TagSource {
    ExifTool,
    NativeContainer,
    C2pa,
    StealthLsb,
    NtfsAds,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataTag {
    pub id: String,
    pub group_family0: String,
    pub group_family1: String,
    pub group_family3: String,
    pub tag_key: String,
    pub writable_key: String,
    pub label: String,
    pub value: String,
    pub raw_value_json: Value,
    pub value_type: String,
    pub byte_len: usize,
    pub writable: bool,
    pub is_ai_related: bool,
    pub is_privacy_sensitive: bool,
    pub risk_level: RiskLevel,
    pub source: TagSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSummary {
    pub path: String,
    pub file_name: String,
    pub extension: String,
    pub detected_format: String,
    pub mime_type: String,
    pub byte_size: u64,
    pub sha256: String,
    pub created_utc: Option<String>,
    pub modified_utc: Option<String>,
    pub accessed_utc: Option<String>,
    pub is_readonly: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewAssets {
    pub main_image_data_url: Option<String>,
    pub can_native_webview_render: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub color_info: Option<String>,
    pub embedded_thumbnail_data_url: Option<String>,
    pub thumbnail_width: Option<u32>,
    pub thumbnail_height: Option<u32>,
    pub thumbnail_aspect_mismatch: bool,
    pub thumbnail_warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyValueEntry {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct A1111Params {
    pub source_location: String,
    pub positive_prompt: String,
    pub negative_prompt: String,
    pub parameters: Vec<KeyValueEntry>,
    pub raw_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SamplerSummary {
    pub node_id: String,
    pub sampler: Option<String>,
    pub scheduler: Option<String>,
    pub steps: Option<String>,
    pub cfg: Option<String>,
    pub seed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComfyUiData {
    pub source_location: String,
    pub prompt_json: Option<String>,
    pub workflow_json: Option<String>,
    pub extracted_models: Vec<String>,
    pub extracted_loras: Vec<String>,
    pub extracted_positive_prompts: Vec<String>,
    pub extracted_negative_prompts: Vec<String>,
    pub extracted_samplers: Vec<SamplerSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NovelAiData {
    pub title: Option<String>,
    pub description: Option<String>,
    pub software: Option<String>,
    pub source: Option<String>,
    pub comment_json: Option<String>,
    pub raw_fields: Vec<KeyValueEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvokeAiData {
    pub format_kind: String,
    pub raw_json: String,
    pub fields: Vec<KeyValueEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MidjourneyData {
    pub prompt: String,
    pub job_id: Option<String>,
    pub author: Option<String>,
    pub creation_time: Option<String>,
    pub flags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct C2paActionSummary {
    pub action: String,
    pub software_agent: Option<String>,
    pub digital_source_type: Option<String>,
    pub when: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct C2paReport {
    pub validation_state: String,
    pub validation_errors: Vec<String>,
    pub active_generator: Option<String>,
    pub claim_generator_info: Vec<String>,
    pub signer_issuer: Option<String>,
    pub signer_subject: Option<String>,
    pub actions: Vec<C2paActionSummary>,
    pub ingredients: Vec<String>,
    pub raw_manifest_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StealthLsbReport {
    pub detected: bool,
    pub mode: String,
    pub compressed: bool,
    pub bit_length: usize,
    pub byte_length: usize,
    pub decoded_text: String,
    pub parsed_json: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiMetadataReport {
    pub detected: bool,
    pub generators: Vec<String>,
    pub pixel_watermark_advisory: Option<String>,
    pub a1111: Option<A1111Params>,
    pub comfyui: Option<ComfyUiData>,
    pub novelai: Option<NovelAiData>,
    pub invokeai: Option<InvokeAiData>,
    pub midjourney: Option<MidjourneyData>,
    pub c2pa: Option<C2paReport>,
    pub iptc_digital_source_type: Option<String>,
    pub stealth_lsb: Option<StealthLsbReport>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChunkCategory {
    Structure,
    Pixel,
    ColorProfile,
    Metadata,
    AiPayload,
    Thumbnail,
    Unknown,
    Trailing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerChunk {
    pub index: usize,
    pub id: String,
    pub category: ChunkCategory,
    pub offset: u64,
    pub length: u64,
    pub summary: String,
    pub text_preview: Option<String>,
    pub raw_preview_hex: String,
    pub removable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrailingBytesInfo {
    pub offset: u64,
    pub length: u64,
    pub preview_hex: String,
    pub preview_ascii: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerReport {
    pub format: String,
    pub file_size: u64,
    pub chunks: Vec<ContainerChunk>,
    pub trailing_bytes: Option<TrailingBytesInfo>,
    pub anomalies: Vec<String>,
    pub supports_native_surgical_strip: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NtfsStreamInfo {
    pub stream_name: String,
    pub byte_size: u64,
    pub content_preview: Option<String>,
    pub zone_id: Option<String>,
    pub referrer_url: Option<String>,
    pub host_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RiskSummary {
    pub has_gps: bool,
    pub gps_coordinates: Option<String>,
    pub has_device_serial: bool,
    pub has_ai_metadata: bool,
    pub has_c2pa: bool,
    pub has_stealth_lsb: bool,
    pub has_zone_identifier: bool,
    pub has_embedded_thumbnail: bool,
    pub has_trailing_bytes: bool,
    pub has_icc_profile: bool,
    pub total_metadata_tags: usize,
    pub writable_tags: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageInspectionResult {
    pub file: FileSummary,
    pub preview: PreviewAssets,
    pub tags: Vec<MetadataTag>,
    pub ai: AiMetadataReport,
    pub containers: ContainerReport,
    pub ntfs_streams: Vec<NtfsStreamInfo>,
    pub risk_summary: RiskSummary,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StripPreset {
    CustomEdits,
    StripAllKeepIcc,
    StripStrictZero,
    StripAiOnly,
    StripPrivacyLocationOnly,
    NuclearPixelReencode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagWriteOp {
    pub writable_key: String,
    pub value: Option<String>,
    pub is_delete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkRemovalTarget {
    pub index: usize,
    pub id: String,
    pub offset: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PngTextChunkEdit {
    pub keyword: String,
    pub text: Option<String>,
    pub is_delete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditPlan {
    pub mode: StripPreset,
    pub tag_updates: Vec<TagWriteOp>,
    pub chunk_removals: Vec<ChunkRemovalTarget>,
    pub png_text_edits: Vec<PngTextChunkEdit>,
    pub keep_icc: bool,
    pub strip_thumbnail: bool,
    pub strip_trailing_bytes: bool,
    pub strip_stealth_lsb: bool,
    pub strip_ntfs_ads: bool,
    pub nuclear_target_format: Option<String>,
    pub nuclear_jpeg_quality: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputOptions {
    pub overwrite_in_place: bool,
    pub create_backup: bool,
    pub suffix: String,
    pub output_dir: Option<String>,
    pub preserve_timestamps: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffEntry {
    pub category: String,
    pub target: String,
    pub action: String,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffPreview {
    pub mode: StripPreset,
    pub entries: Vec<DiffEntry>,
    pub warnings: Vec<String>,
    pub estimated_actions_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyResult {
    pub source_path: String,
    pub output_path: String,
    pub success: bool,
    pub before_tag_count: usize,
    pub after_tag_count: usize,
    pub before_byte_size: u64,
    pub after_byte_size: u64,
    pub stealth_cleaned: bool,
    pub ads_cleaned: bool,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchScanItem {
    pub path: String,
    pub file_name: String,
    pub extension: String,
    pub byte_size: u64,
    pub detected_format: String,
    pub risk_summary: RiskSummary,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchProgressEvent {
    pub completed: usize,
    pub total: usize,
    pub current_file: String,
    pub result: Option<ApplyResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchRunReport {
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub cancelled: bool,
    pub results: Vec<ApplyResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineHealth {
    pub exiftool_available: bool,
    pub exiftool_version: Option<String>,
    pub exiftool_path: Option<String>,
    pub c2pa_enabled: bool,
    pub ntfs_ads_supported: bool,
}
