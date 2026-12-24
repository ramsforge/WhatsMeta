import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import type {
  ApplyResult,
  BatchProgressEvent,
  BatchRunReport,
  BatchScanItem,
  DiffPreview,
  EditPlan,
  EngineHealth,
  ImageInspectionResult,
  OutputOptions,
  StripPreset,
  UpdateStatusSnapshot,
  UpdaterSettings,
} from "../types/metadata";

export const api = {
  checkEngineHealth: () => invoke<EngineHealth>("check_engine_health"),
  expandPaths: (paths: string[], recursive: boolean) =>
    invoke<string[]>("expand_paths", { paths, recursive }),
  inspectImage: (path: string) =>
    invoke<ImageInspectionResult>("inspect_image", { path }),
  inspectBatchScan: (paths: string[]) =>
    invoke<BatchScanItem[]>("inspect_batch_scan", { paths }),
  previewDiff: (path: string, plan: EditPlan) =>
    invoke<DiffPreview>("preview_diff", { path, plan }),
  applyChanges: (
    path: string,
    plan: EditPlan,
    outputOptions: OutputOptions
  ) => invoke<ApplyResult>("apply_changes", { path, plan, outputOptions }),
  runBatch: (
    paths: string[],
    plan: EditPlan,
    outputOptions: OutputOptions
  ) => invoke<BatchRunReport>("run_batch", { paths, plan, outputOptions }),
  cancelBatch: () => invoke<void>("cancel_batch"),
  exportAuditReport: (path: string, content: string) =>
    invoke<void>("export_audit_report", { path, content }),
  updaterGetStatus: () => invoke<UpdateStatusSnapshot>("updater_get_status"),
  updaterCheckNow: () => invoke<UpdateStatusSnapshot>("updater_check_now"),
  updaterDownloadNow: () => invoke<UpdateStatusSnapshot>("updater_download_now"),
  updaterCancelDownload: () => invoke<void>("updater_cancel_download"),
  updaterUpdateSettings: (settings: UpdaterSettings) =>
    invoke<UpdateStatusSnapshot>("updater_update_settings", { settings }),
  updaterRestartAndApply: () => invoke<void>("updater_restart_and_apply"),
  updaterClearStaged: () => invoke<void>("updater_clear_staged"),
};

export function onUpdaterState(
  handler: (snap: UpdateStatusSnapshot) => void
): Promise<UnlistenFn> {
  return listen<UpdateStatusSnapshot>("updater://state", (e) => handler(e.payload));
}

export function toAssetUrl(filePath: string, cacheBust?: number): string {
  const base = convertFileSrc(filePath);
  return cacheBust ? `${base}${base.includes("?") ? "&" : "?"}t=${cacheBust}` : base;
}

export async function pickImageFiles(): Promise<string[]> {
  const selected = await open({
    multiple: true,
    directory: false,
    title: "Select Image(s) to Inspect",
    filters: [
      {
        name: "All Supported Images",
        extensions: [
          "png",
          "jpg",
          "jpeg",
          "webp",
          "gif",
          "avif",
          "heic",
          "heif",
          "jxl",
          "jp2",
          "tif",
          "tiff",
          "dng",
          "cr2",
          "cr3",
          "nef",
          "arw",
          "raf",
          "orf",
          "rw2",
          "psd",
          "psb",
          "tga",
          "dds",
          "bmp",
          "ico",
          "svg",
          "exr",
        ],
      },
      { name: "All Files", extensions: ["*"] },
    ],
  });
  if (!selected) return [];
  return Array.isArray(selected) ? selected : [selected];
}

export async function pickFolder(): Promise<string | null> {
  const selected = await open({
    multiple: false,
    directory: true,
    title: "Select Image Folder",
  });
  return typeof selected === "string" ? selected : null;
}

export async function pickSaveReportPath(
  defaultName: string,
  ext: "json" | "csv"
): Promise<string | null> {
  return await save({
    title: "Export Forensic Audit Report",
    defaultPath: defaultName,
    filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
  });
}

export function onBatchProgress(
  handler: (ev: BatchProgressEvent) => void
): Promise<UnlistenFn> {
  return listen<BatchProgressEvent>("batch://progress", (e) => handler(e.payload));
}

export function subscribeDragDrop(
  onEnter: () => void,
  onLeave: () => void,
  onDrop: (paths: string[]) => void
): Promise<UnlistenFn> {
  return getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type === "enter" || event.payload.type === "over") {
      onEnter();
    } else if (event.payload.type === "leave") {
      onLeave();
    } else if (event.payload.type === "drop") {
      onLeave();
      onDrop(event.payload.paths);
    }
  });
}

export function createDefaultOutputOptions(): OutputOptions {
  return {
    overwrite_in_place: false,
    create_backup: true,
    suffix: "_clean",
    output_dir: null,
    preserve_timestamps: false,
  };
}

export function buildPresetPlan(
  mode: StripPreset,
  options?: {
    keepIcc?: boolean;
    nuclearFormat?: string;
    nuclearQuality?: number;
  }
): EditPlan {
  const keepIcc =
    mode === "strip_all_keep_icc"
      ? (options?.keepIcc ?? true)
      : mode === "strip_strict_zero" || mode === "nuclear_pixel_reencode"
        ? false
        : true;

  return {
    mode,
    tag_updates: [],
    chunk_removals: [],
    png_text_edits: [],
    keep_icc: keepIcc,
    strip_thumbnail: mode !== "strip_ai_only",
    strip_trailing_bytes:
      mode === "strip_all_keep_icc" ||
      mode === "strip_strict_zero" ||
      mode === "nuclear_pixel_reencode",
    strip_stealth_lsb:
      mode === "strip_all_keep_icc" ||
      mode === "strip_strict_zero" ||
      mode === "strip_ai_only" ||
      mode === "nuclear_pixel_reencode",
    strip_ntfs_ads:
      mode === "strip_all_keep_icc" ||
      mode === "strip_strict_zero" ||
      mode === "strip_privacy_location_only" ||
      mode === "nuclear_pixel_reencode",
    nuclear_target_format:
      mode === "nuclear_pixel_reencode" ? (options?.nuclearFormat ?? "png") : null,
    nuclear_jpeg_quality:
      mode === "nuclear_pixel_reencode" ? (options?.nuclearQuality ?? 95) : null,
  };
}

export function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const idx = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const val = bytes / Math.pow(1024, idx);
  return `${val.toFixed(idx === 0 ? 0 : 1)} ${units[idx]}`;
}

export function buildCsvAuditReport(results: ApplyResult[]): string {
  const escape = (s: string) => `"${s.replace(/"/g, '""')}"`;
  const header = [
    "source_path",
    "output_path",
    "success",
    "before_tags",
    "after_tags",
    "before_bytes",
    "after_bytes",
    "stealth_cleaned",
    "ads_cleaned",
    "error",
  ].join(",");

  const rows = results.map((r) =>
    [
      escape(r.source_path),
      escape(r.output_path),
      String(r.success),
      String(r.before_tag_count),
      String(r.after_tag_count),
      String(r.before_byte_size),
      String(r.after_byte_size),
      String(r.stealth_cleaned),
      String(r.ads_cleaned),
      escape(r.error ?? ""),
    ].join(",")
  );

  return [header, ...rows].join("\n");
}
