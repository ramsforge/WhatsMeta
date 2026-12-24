import type {
  EngineHealth,
  ImageInspectionResult,
  UpdateStatusSnapshot,
} from "../types/metadata";
import { formatBytes } from "../api/tauri";

interface StatusBarProps {
  health: EngineHealth | null;
  queueCount: number;
  inspection: ImageInspectionResult | null;
  loading: boolean;
  pendingEditCount: number;
  updater: UpdateStatusSnapshot | null;
  onOpenUpdater: () => void;
}

export function StatusBar({
  health,
  queueCount,
  inspection,
  loading,
  pendingEditCount,
  updater,
  onOpenUpdater,
}: StatusBarProps) {
  const updatePill = (() => {
    if (!updater) return { label: "Check Updates", tone: "neutral" as const };
    switch (updater.phase) {
      case "checking":
        return { label: "Checking updates...", tone: "neutral" as const };
      case "downloading":
        return {
          label: `Downloading update ${updater.progress ? `${Math.round(updater.progress.percent)}%` : ""}`,
          tone: "accent" as const,
        };
      case "verifying":
        return { label: "Verifying update...", tone: "accent" as const };
      case "ready_to_install":
        return {
          label: `Restart to Update (v${updater.staged_update?.version ?? ""})`,
          tone: "ready" as const,
        };
      case "available":
        return {
          label: `Update Available (v${updater.available_release?.version ?? ""})`,
          tone: "accent" as const,
        };
      case "up_to_date":
        return { label: `v${updater.current_version}`, tone: "neutral" as const };
      case "error":
        return { label: "Update Check Failed", tone: "warn" as const };
      default:
        return { label: `v${updater.current_version}`, tone: "neutral" as const };
    }
  })();

  const pillCls =
    updatePill.tone === "ready"
      ? "text-[#6ccb5f] hover:text-[#98e08e]"
      : updatePill.tone === "accent"
        ? "text-[#60cdff] hover:text-[#92dbff]"
        : updatePill.tone === "warn"
          ? "text-[#d9a441] hover:text-[#f0c770]"
          : "text-[#969696] hover:text-[#e0e0e0]";

  return (
    <footer className="h-6 bg-[#202020] border-t border-[#323232] px-3 flex items-center justify-between text-[11px] text-[#969696] shrink-0 select-none">
      <div className="flex items-center gap-3 min-w-0">
        <span className="text-[#c8c8c8]">
          {loading ? "Inspecting..." : "Ready"}
        </span>
        <Sep />
        <span>
          {queueCount} {queueCount === 1 ? "item" : "items"}
        </span>
        {inspection && (
          <>
            <Sep />
            <span>
              {inspection.file.detected_format} · {formatBytes(inspection.file.byte_size)}
            </span>
            {inspection.preview.width && inspection.preview.height && (
              <>
                <Sep />
                <span>
                  {inspection.preview.width} × {inspection.preview.height} px
                </span>
              </>
            )}
            <Sep />
            <span>
              {inspection.risk_summary.total_metadata_tags} metadata tags (
              {inspection.risk_summary.writable_tags} writable)
            </span>
            {pendingEditCount > 0 && (
              <>
                <Sep />
                <span className="text-[#60cdff] font-medium">
                  {pendingEditCount} unsaved change(s)
                </span>
              </>
            )}
          </>
        )}
      </div>

      <div className="flex items-center gap-3 shrink-0">
        <button
          onClick={onOpenUpdater}
          className={`font-medium cursor-pointer transition-colors ${pillCls}`}
          title="Open WhatsMeta Updater & Release Notes"
        >
          {updatePill.label}
        </button>
        <Sep />
        <span className="flex items-center gap-1.5">
          <span
            className={`w-1.5 h-1.5 rounded-full ${
              health?.exiftool_available ? "bg-[#6ccb5f]" : "bg-[#d9a441]"
            }`}
          />
          {health?.exiftool_available
            ? `ExifTool ${health.exiftool_version ?? ""}`
            : "ExifTool Unavailable"}
        </span>
        <Sep />
        <span>C2PA</span>
        {health?.ntfs_ads_supported && (
          <>
            <Sep />
            <span>NTFS ADS</span>
          </>
        )}
      </div>
    </footer>
  );
}

function Sep() {
  return <span className="text-[#3d3d3d]">|</span>;
}
