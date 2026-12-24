export type RiskLevel = "none" | "low" | "medium" | "high" | "critical";

export type TagSource =
  | "exif_tool"
  | "native_container"
  | "c2pa"
  | "stealth_lsb"
  | "ntfs_ads";

export interface MetadataTag {
  id: string;
  group_family0: string;
  group_family1: string;
  group_family3: string;
  tag_key: string;
  writable_key: string;
  label: string;
  value: string;
  raw_value_json: unknown;
  value_type: string;
  byte_len: number;
  writable: boolean;
  is_ai_related: boolean;
  is_privacy_sensitive: boolean;
  risk_level: RiskLevel;
  source: TagSource;
}

export interface FileSummary {
  path: string;
  file_name: string;
  extension: string;
  detected_format: string;
  mime_type: string;
  byte_size: number;
  sha256: string;
  created_utc: string | null;
  modified_utc: string | null;
  accessed_utc: string | null;
  is_readonly: boolean;
}

export interface PreviewAssets {
  main_image_data_url: string | null;
  can_native_webview_render: boolean;
  width: number | null;
  height: number | null;
  color_info: string | null;
  embedded_thumbnail_data_url: string | null;
  thumbnail_width: number | null;
  thumbnail_height: number | null;
  thumbnail_aspect_mismatch: boolean;
  thumbnail_warning: string | null;
}

export interface KeyValueEntry {
  key: string;
  value: string;
}

export interface A1111Params {
  source_location: string;
  positive_prompt: string;
  negative_prompt: string;
  parameters: KeyValueEntry[];
  raw_text: string;
}

export interface SamplerSummary {
  node_id: string;
  sampler: string | null;
  scheduler: string | null;
  steps: string | null;
  cfg: string | null;
  seed: string | null;
}

export interface ComfyUiData {
  source_location: string;
  prompt_json: string | null;
  workflow_json: string | null;
  extracted_models: string[];
  extracted_loras: string[];
  extracted_positive_prompts: string[];
  extracted_negative_prompts: string[];
  extracted_samplers: SamplerSummary[];
}

export interface NovelAiData {
  title: string | null;
  description: string | null;
  software: string | null;
  source: string | null;
  comment_json: string | null;
  raw_fields: KeyValueEntry[];
}

export interface InvokeAiData {
  format_kind: string;
  raw_json: string;
  fields: KeyValueEntry[];
}

export interface MidjourneyData {
  prompt: string;
  job_id: string | null;
  author: string | null;
  creation_time: string | null;
  flags: string[];
}

export interface C2paActionSummary {
  action: string;
  software_agent: string | null;
  digital_source_type: string | null;
  when: string | null;
}

export interface C2paReport {
  validation_state: string;
  validation_errors: string[];
  active_generator: string | null;
  claim_generator_info: string[];
  signer_issuer: string | null;
  signer_subject: string | null;
  actions: C2paActionSummary[];
  ingredients: string[];
  raw_manifest_json: string;
}

export interface StealthLsbReport {
  detected: boolean;
  mode: string;
  compressed: boolean;
  bit_length: number;
  byte_length: number;
  decoded_text: string;
  parsed_json: unknown | null;
}

export interface AiMetadataReport {
  detected: boolean;
  generators: string[];
  pixel_watermark_advisory: string | null;
  a1111: A1111Params | null;
  comfyui: ComfyUiData | null;
  novelai: NovelAiData | null;
  invokeai: InvokeAiData | null;
  midjourney: MidjourneyData | null;
  c2pa: C2paReport | null;
  iptc_digital_source_type: string | null;
  stealth_lsb: StealthLsbReport | null;
}

export type ChunkCategory =
  | "structure"
  | "pixel"
  | "color_profile"
  | "metadata"
  | "ai_payload"
  | "thumbnail"
  | "unknown"
  | "trailing";

export interface ContainerChunk {
  index: number;
  id: string;
  category: ChunkCategory;
  offset: number;
  length: number;
  summary: string;
  text_preview: string | null;
  raw_preview_hex: string;
  removable: boolean;
}

export interface TrailingBytesInfo {
  offset: number;
  length: number;
  preview_hex: string;
  preview_ascii: string;
}

export interface ContainerReport {
  format: string;
  file_size: number;
  chunks: ContainerChunk[];
  trailing_bytes: TrailingBytesInfo | null;
  anomalies: string[];
  supports_native_surgical_strip: boolean;
}

export interface NtfsStreamInfo {
  stream_name: string;
  byte_size: number;
  content_preview: string | null;
  zone_id: string | null;
  referrer_url: string | null;
  host_url: string | null;
}

export interface RiskSummary {
  has_gps: boolean;
  gps_coordinates: string | null;
  has_device_serial: boolean;
  has_ai_metadata: boolean;
  has_c2pa: boolean;
  has_stealth_lsb: boolean;
  has_zone_identifier: boolean;
  has_embedded_thumbnail: boolean;
  has_trailing_bytes: boolean;
  has_icc_profile: boolean;
  total_metadata_tags: number;
  writable_tags: number;
}

export interface ImageInspectionResult {
  file: FileSummary;
  preview: PreviewAssets;
  tags: MetadataTag[];
  ai: AiMetadataReport;
  containers: ContainerReport;
  ntfs_streams: NtfsStreamInfo[];
  risk_summary: RiskSummary;
  warnings: string[];
}

export type StripPreset =
  | "custom_edits"
  | "strip_all_keep_icc"
  | "strip_strict_zero"
  | "strip_ai_only"
  | "strip_privacy_location_only"
  | "nuclear_pixel_reencode";

export interface TagWriteOp {
  writable_key: string;
  value: string | null;
  is_delete: boolean;
}

export interface ChunkRemovalTarget {
  index: number;
  id: string;
  offset: number;
}

export interface PngTextChunkEdit {
  keyword: string;
  text: string | null;
  is_delete: boolean;
}

export interface EditPlan {
  mode: StripPreset;
  tag_updates: TagWriteOp[];
  chunk_removals: ChunkRemovalTarget[];
  png_text_edits: PngTextChunkEdit[];
  keep_icc: boolean;
  strip_thumbnail: boolean;
  strip_trailing_bytes: boolean;
  strip_stealth_lsb: boolean;
  strip_ntfs_ads: boolean;
  nuclear_target_format: string | null;
  nuclear_jpeg_quality: number | null;
}

export interface OutputOptions {
  overwrite_in_place: boolean;
  create_backup: boolean;
  suffix: string;
  output_dir: string | null;
  preserve_timestamps: boolean;
}

export interface DiffEntry {
  category: string;
  target: string;
  action: string;
  old_value: string | null;
  new_value: string | null;
}

export interface DiffPreview {
  mode: StripPreset;
  entries: DiffEntry[];
  warnings: string[];
  estimated_actions_count: number;
}

export interface ApplyResult {
  source_path: string;
  output_path: string;
  success: boolean;
  before_tag_count: number;
  after_tag_count: number;
  before_byte_size: number;
  after_byte_size: number;
  stealth_cleaned: boolean;
  ads_cleaned: boolean;
  warnings: string[];
  error: string | null;
}

export interface BatchScanItem {
  path: string;
  file_name: string;
  extension: string;
  byte_size: number;
  detected_format: string;
  risk_summary: RiskSummary;
  error: string | null;
}

export interface BatchProgressEvent {
  completed: number;
  total: number;
  current_file: string;
  result: ApplyResult | null;
}

export interface BatchRunReport {
  total: number;
  succeeded: number;
  failed: number;
  cancelled: boolean;
  results: ApplyResult[];
}

export interface EngineHealth {
  exiftool_available: boolean;
  exiftool_version: string | null;
  exiftool_path: string | null;
  c2pa_enabled: boolean;
  ntfs_ads_supported: boolean;
}

export interface UpdaterSettings {
  github_repo: string;
  auto_check: boolean;
  auto_download_background: boolean;
  include_prereleases: boolean;
  require_signed: boolean;
  etag: string | null;
  last_checked_utc: string | null;
  cached_release: ReleaseInfo | null;
}

export interface ReleaseAssetInfo {
  name: string;
  download_url: string;
  size: number;
  api_digest_sha256: string | null;
}

export interface ReleaseInfo {
  tag_name: string;
  version: string;
  name: string;
  body: string;
  published_at: string;
  prerelease: boolean;
  html_url: string;
  installer_asset: ReleaseAssetInfo | null;
  checksum_asset: ReleaseAssetInfo | null;
}

export type SignatureStatus =
  | { kind: "trusted" }
  | { kind: "unsigned" }
  | { kind: "invalid_or_untrusted"; code: string; message: string };

export interface StagedUpdate {
  version: string;
  tag_name: string;
  installer_path: string;
  expected_sha256: string;
  actual_sha256: string;
  signature_status: SignatureStatus;
  release_notes: string;
  verified_utc: string;
}

export interface DownloadProgress {
  bytes_downloaded: number;
  total_bytes: number;
  percent: number;
  speed_bytes_per_sec: number;
}

export type UpdaterPhase =
  | "idle"
  | "checking"
  | "up_to_date"
  | "available"
  | "downloading"
  | "verifying"
  | "ready_to_install"
  | "error";

export interface UpdateStatusSnapshot {
  current_version: string;
  phase: UpdaterPhase;
  available_release: ReleaseInfo | null;
  staged_update: StagedUpdate | null;
  progress: DownloadProgress | null;
  last_error: string | null;
  rate_limit_reset_utc: string | null;
  settings: UpdaterSettings;
}

