import { useState } from "react";
import { AlertTriangle, Copy, Check, Image as ImageIcon } from "lucide-react";
import type { ImageInspectionResult } from "../types/metadata";
import { formatBytes, toAssetUrl } from "../api/tauri";
import { RiskPills } from "./RiskPills";

interface ImagePreviewPaneProps {
  data: ImageInspectionResult;
  refreshTick: number;
}

export function ImagePreviewPane({ data, refreshTick }: ImagePreviewPaneProps) {
  const [showThumb, setShowThumb] = useState(false);
  const [copiedSha, setCopiedSha] = useState(false);

  const mainSrc = data.preview.main_image_data_url
    ? data.preview.main_image_data_url
    : data.preview.can_native_webview_render
      ? toAssetUrl(data.file.path, refreshTick)
      : null;

  const displaySrc =
    showThumb && data.preview.embedded_thumbnail_data_url
      ? data.preview.embedded_thumbnail_data_url
      : mainSrc;

  const copySha = () => {
    navigator.clipboard.writeText(data.file.sha256);
    setCopiedSha(true);
    setTimeout(() => setCopiedSha(false), 1400);
  };

  return (
    <aside className="w-76 border-l border-[#323232] bg-[#202020] flex flex-col shrink-0 overflow-y-auto">
      {/* Header matching File Explorer Details Pane */}
      <div className="px-3.5 py-2.5 border-b border-[#2b2b2b]">
        <div className="text-[13px] font-semibold text-[#f3f3f3] truncate" title={data.file.file_name}>
          {data.file.file_name}
        </div>
        <div className="text-[11px] text-[#969696]">
          {data.file.detected_format} File · {formatBytes(data.file.byte_size)}
        </div>
      </div>

      {/* Preview Box */}
      <div className="p-3.5 border-b border-[#2b2b2b] space-y-2.5">
        <div className="relative rounded-[4px] bg-[#141414] border border-[#323232] overflow-hidden aspect-square flex items-center justify-center">
          {displaySrc ? (
            <img
              src={displaySrc}
              alt={data.file.file_name}
              className="max-w-full max-h-full object-contain"
            />
          ) : (
            <div className="flex flex-col items-center gap-1.5 text-[#848484] text-[12px]">
              <ImageIcon className="w-7 h-7" />
              <span>No preview for {data.file.detected_format}</span>
            </div>
          )}

          {data.preview.embedded_thumbnail_data_url && (
            <div className="absolute bottom-2 right-2 flex bg-[#202020] border border-[#3a3a3a] rounded-[4px] p-0.5 text-[11px]">
              <button
                onClick={() => setShowThumb(false)}
                className={`px-2 py-0.5 rounded-[3px] cursor-pointer ${
                  !showThumb
                    ? "bg-[#0078d4] text-white font-medium"
                    : "text-[#c8c8c8] hover:text-white"
                }`}
              >
                Image
              </button>
              <button
                onClick={() => setShowThumb(true)}
                className={`px-2 py-0.5 rounded-[3px] cursor-pointer ${
                  showThumb
                    ? "bg-[#d9a441] text-[#191919] font-medium"
                    : "text-[#c8c8c8] hover:text-white"
                }`}
              >
                IFD1 Thumb
              </button>
            </div>
          )}
        </div>

        {data.preview.thumbnail_warning && (
          <div className="p-2 rounded-[4px] bg-[#332b19] border border-[#5c4b23] text-[11.5px] text-[#f4d78b] flex items-start gap-2">
            <AlertTriangle className="w-4 h-4 text-[#d9a441] shrink-0 mt-0.5" />
            <span>{data.preview.thumbnail_warning}</span>
          </div>
        )}
      </div>

      {/* File Properties List (Explorer Details style: clean label/value rows) */}
      <div className="p-3.5 space-y-4 text-[12px]">
        <div>
          <div className="text-[11px] font-semibold uppercase tracking-wide text-[#969696] mb-1.5">
            Detected Exposure
          </div>
          <RiskPills risk={data.risk_summary} />
        </div>

        <div className="border-t border-[#2d2d2d] pt-3">
          <div className="text-[11px] font-semibold uppercase tracking-wide text-[#969696] mb-2">
            Properties
          </div>
          <dl className="space-y-1.5">
            <PropRow label="Format" value={`${data.file.detected_format} (${data.file.mime_type})`} />
            <PropRow
              label="Dimensions"
              value={
                data.preview.width && data.preview.height
                  ? `${data.preview.width} × ${data.preview.height} px`
                  : "Unknown"
              }
            />
            {data.preview.color_info && <PropRow label="Pixel Type" value={data.preview.color_info} />}
            <PropRow label="File Size" value={`${formatBytes(data.file.byte_size)} (${data.file.byte_size.toLocaleString()} B)`} />
            <PropRow
              label="Metadata"
              value={`${data.risk_summary.total_metadata_tags} tags (${data.risk_summary.writable_tags} writable)`}
            />
            <PropRow label="Containers" value={`${data.containers.chunks.length} segments`} />
            <PropRow label="Attributes" value={data.file.is_readonly ? "Read-only" : "Read / Write"} />
            {data.file.modified_utc && (
              <PropRow label="Modified" value={data.file.modified_utc} mono />
            )}
            {data.file.created_utc && (
              <PropRow label="Created" value={data.file.created_utc} mono />
            )}
            <div className="flex items-center justify-between gap-2 pt-1">
              <dt className="text-[#969696]">SHA-256</dt>
              <dd>
                <button
                  onClick={copySha}
                  className="inline-flex items-center gap-1 font-mono-tech text-[11px] text-[#60cdff] hover:underline cursor-pointer"
                  title={data.file.sha256}
                >
                  {data.file.sha256.slice(0, 14)}…
                  {copiedSha ? (
                    <Check className="w-3 h-3 text-[#6ccb5f]" />
                  ) : (
                    <Copy className="w-3 h-3" />
                  )}
                </button>
              </dd>
            </div>
          </dl>
        </div>
      </div>
    </aside>
  );
}

function PropRow({
  label,
  value,
  mono = false,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  return (
    <div className="flex items-baseline justify-between gap-3">
      <dt className="text-[#969696] shrink-0">{label}</dt>
      <dd
        className={`text-[#e0e0e0] text-right truncate ${
          mono ? "font-mono-tech text-[11px]" : ""
        }`}
        title={value}
      >
        {value}
      </dd>
    </div>
  );
}
