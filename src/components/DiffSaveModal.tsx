import { useState } from "react";
import { X, AlertTriangle, CheckCircle2, FolderOpen } from "lucide-react";
import type { ApplyResult, DiffPreview, EditPlan, OutputOptions } from "../types/metadata";
import { formatBytes, pickFolder } from "../api/tauri";

interface DiffSaveModalProps {
  filePath: string;
  plan: EditPlan;
  diff: DiffPreview;
  outputOptions: OutputOptions;
  onChangePlan: (p: EditPlan) => void;
  onChangeOutput: (o: OutputOptions) => void;
  onClose: () => void;
  onConfirmApply: () => Promise<ApplyResult>;
}

export function DiffSaveModal({
  plan,
  diff,
  outputOptions,
  onChangePlan,
  onChangeOutput,
  onClose,
  onConfirmApply,
}: DiffSaveModalProps) {
  const [applying, setApplying] = useState(false);
  const [result, setResult] = useState<ApplyResult | null>(null);

  const runApply = async () => {
    setApplying(true);
    try {
      const res = await onConfirmApply();
      setResult(res);
    } finally {
      setApplying(false);
    }
  };

  const pickDestDir = async () => {
    const dir = await pickFolder();
    if (dir) {
      onChangeOutput({ ...outputOptions, output_dir: dir });
    }
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/65 flex items-center justify-center p-4">
      <div className="w-full max-w-3xl max-h-[86vh] rounded-[6px] border border-[#3d3d3d] bg-[#242424] shadow-2xl flex flex-col overflow-hidden">
        {/* Title Bar */}
        <div className="px-4 py-3 bg-[#202020] border-b border-[#323232] flex items-center justify-between">
          <div>
            <h2 className="text-[14px] font-semibold text-[#f3f3f3]">
              Review &amp; Apply Metadata Changes
            </h2>
            <p className="text-[11.5px] text-[#969696]">
              Operation: <span className="font-mono-tech text-[#e0e0e0]">{plan.mode}</span> ·{" "}
              {diff.estimated_actions_count} pending action(s)
            </p>
          </div>
          <button
            onClick={onClose}
            className="p-1 rounded-[4px] hover:bg-[#323232] text-[#969696] hover:text-[#f3f3f3] cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-4 overflow-y-auto space-y-3.5 flex-1 bg-[#1e1e1e]">
          {diff.warnings.length > 0 && (
            <div className="space-y-1.5">
              {diff.warnings.map((w, i) => (
                <div
                  key={i}
                  className="p-2.5 rounded-[4px] bg-[#332b19] border border-[#5c4b23] text-[12px] text-[#f4d78b] flex items-start gap-2"
                >
                  <AlertTriangle className="w-4 h-4 text-[#d9a441] shrink-0 mt-0.5" />
                  <span>{w}</span>
                </div>
              ))}
            </div>
          )}

          {/* Output Options Panel */}
          <div className="rounded-[4px] bg-[#242424] border border-[#323232] p-3 space-y-2.5 text-[12px]">
            <div className="text-[11px] font-semibold uppercase tracking-wide text-[#969696]">
              Output &amp; Sanitization Options
            </div>

            {plan.mode === "strip_all_keep_icc" && (
              <label className="flex items-center gap-2 text-[#e0e0e0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={plan.keep_icc}
                  onChange={(e) => onChangePlan({ ...plan, keep_icc: e.target.checked })}
                  className="accent-[#0078d4]"
                />
                Preserve ICC Color Profile (prevents Display P3 / AdobeRGB color shifts)
              </label>
            )}

            {plan.mode === "nuclear_pixel_reencode" && (
              <div className="flex flex-wrap items-center gap-4">
                <div className="flex items-center gap-2">
                  <span className="text-[#969696]">Target Format:</span>
                  <select
                    value={plan.nuclear_target_format ?? "png"}
                    onChange={(e) =>
                      onChangePlan({ ...plan, nuclear_target_format: e.target.value })
                    }
                    className="h-7 rounded-[4px] bg-[#191919] border border-[#363636] px-2 text-[12px] text-[#f3f3f3]"
                  >
                    <option value="png">PNG (Lossless)</option>
                    <option value="webp">WebP</option>
                    <option value="jpeg">JPEG (Lossy)</option>
                    <option value="tiff">TIFF (Lossless)</option>
                    <option value="bmp">BMP</option>
                    <option value="tga">TGA</option>
                  </select>
                </div>
                {plan.nuclear_target_format === "jpeg" && (
                  <div className="flex items-center gap-2">
                    <span className="text-[#969696]">
                      Quality: {plan.nuclear_jpeg_quality ?? 95}
                    </span>
                    <input
                      type="range"
                      min={60}
                      max={100}
                      value={plan.nuclear_jpeg_quality ?? 95}
                      onChange={(e) =>
                        onChangePlan({
                          ...plan,
                          nuclear_jpeg_quality: Number(e.target.value),
                        })
                      }
                      className="accent-[#0078d4]"
                    />
                  </div>
                )}
              </div>
            )}

            <div className="flex flex-wrap items-center gap-6 pt-0.5">
              <label className="flex items-center gap-2 text-[#f3f3f3] cursor-pointer">
                <input
                  type="radio"
                  checked={!outputOptions.overwrite_in_place}
                  onChange={() =>
                    onChangeOutput({ ...outputOptions, overwrite_in_place: false })
                  }
                  className="accent-[#0078d4]"
                />
                Save as clean copy
              </label>
              <label className="flex items-center gap-2 text-[#f2b8b5] cursor-pointer">
                <input
                  type="radio"
                  checked={outputOptions.overwrite_in_place}
                  onChange={() =>
                    onChangeOutput({ ...outputOptions, overwrite_in_place: true })
                  }
                  className="accent-[#0078d4]"
                />
                Overwrite original file in-place
              </label>
            </div>

            {!outputOptions.overwrite_in_place ? (
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-[#969696]">Suffix:</span>
                <input
                  value={outputOptions.suffix}
                  onChange={(e) =>
                    onChangeOutput({ ...outputOptions, suffix: e.target.value })
                  }
                  className="h-7 w-28 rounded-[4px] bg-[#191919] border border-[#363636] focus:border-[#60cdff] px-2 font-mono-tech text-[12px] text-[#f3f3f3] outline-none"
                />
                <button
                  onClick={pickDestDir}
                  className="h-7 px-2.5 rounded-[4px] bg-[#2e2e2e] hover:bg-[#383838] border border-[#3d3d3d] text-[#f3f3f3] flex items-center gap-1.5 cursor-pointer"
                >
                  <FolderOpen className="w-3.5 h-3.5 text-[#c8c8c8]" />
                  {outputOptions.output_dir ? "Change Folder" : "Same Folder as Source"}
                </button>
                {outputOptions.output_dir && (
                  <span className="font-mono-tech text-[11px] text-[#8ecbff] truncate max-w-xs">
                    {outputOptions.output_dir}
                  </span>
                )}
              </div>
            ) : (
              <label className="flex items-center gap-2 text-[#c8c8c8] cursor-pointer">
                <input
                  type="checkbox"
                  checked={outputOptions.create_backup}
                  onChange={(e) =>
                    onChangeOutput({ ...outputOptions, create_backup: e.target.checked })
                  }
                  className="accent-[#0078d4]"
                />
                Create .bak backup file before overwriting
              </label>
            )}

            <label className="flex items-center gap-2 text-[#c8c8c8] cursor-pointer">
              <input
                type="checkbox"
                checked={outputOptions.preserve_timestamps}
                onChange={(e) =>
                  onChangeOutput({
                    ...outputOptions,
                    preserve_timestamps: e.target.checked,
                  })
                }
                className="accent-[#0078d4]"
              />
              Preserve original modified/accessed file timestamps
            </label>
          </div>

          {/* Diff Table */}
          <div className="rounded-[4px] border border-[#323232] bg-[#202020] overflow-hidden">
            <div className="px-3 py-1.5 bg-[#252525] border-b border-[#323232] text-[11px] font-semibold text-[#969696]">
              Pending Changes ({diff.entries.length})
            </div>
            <div className="max-h-60 overflow-y-auto">
              <table className="w-full text-left border-collapse text-[12px]">
                <tbody className="divide-y divide-[#292929]">
                  {diff.entries.map((entry, idx) => {
                    const actionTone =
                      entry.action === "KEEP"
                        ? "text-[#6ccb5f]"
                        : entry.action === "MODIFY" || entry.action === "ADD" || entry.action === "SET"
                          ? "text-[#60cdff]"
                          : "text-[#f28b82]";
                    return (
                      <tr key={idx} className="hover:bg-[#262626]">
                        <td className={`py-1.5 px-3 w-28 font-mono-tech text-[11px] font-semibold align-top ${actionTone}`}>
                          {entry.action}
                        </td>
                        <td className="py-1.5 px-3 align-top">
                          <div className="font-mono-tech text-[#f3f3f3]">{entry.target}</div>
                          {entry.old_value && (
                            <div className="text-[11px] text-[#969696] truncate max-w-lg">
                              Before: {entry.old_value}
                            </div>
                          )}
                          {entry.new_value && (
                            <div className="text-[11px] text-[#8ecbff] truncate max-w-lg">
                              After: {entry.new_value}
                            </div>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                  {diff.entries.length === 0 && (
                    <tr>
                      <td className="py-6 text-center text-[#848484]">
                        No metadata changes detected for this operation.
                      </td>
                    </tr>
                  )}
                </tbody>
              </table>
            </div>
          </div>

          {result && (
            <div
              className={`p-3 rounded-[4px] border text-[12px] space-y-1 ${
                result.success
                  ? "bg-[#1f2c20] border-[#355237] text-[#bfe3bf]"
                  : "bg-[#2e1e1f] border-[#523033] text-[#f2b8b5]"
              }`}
            >
              <div className="flex items-center gap-2 font-semibold">
                <CheckCircle2 className="w-4 h-4 shrink-0" />
                {result.success ? "Saved Successfully" : "Operation Failed"}
              </div>
              {result.success ? (
                <>
                  <div className="font-mono-tech text-[11px] break-all">
                    Output: {result.output_path}
                  </div>
                  <div>
                    Metadata tags: {result.before_tag_count} → {result.after_tag_count} · Size:{" "}
                    {formatBytes(result.before_byte_size)} → {formatBytes(result.after_byte_size)}
                    {result.stealth_cleaned ? " · Stealth LSB wiped" : ""}
                    {result.ads_cleaned ? " · NTFS ADS removed" : ""}
                  </div>
                </>
              ) : (
                <div>{result.error}</div>
              )}
            </div>
          )}
        </div>

        {/* Dialog Footer */}
        <div className="px-4 py-3 border-t border-[#323232] bg-[#202020] flex items-center justify-end gap-2">
          <button
            onClick={onClose}
            className="h-8 px-4 rounded-[4px] bg-[#2d2d2d] hover:bg-[#383838] border border-[#3d3d3d] text-[12px] font-medium text-[#f3f3f3] cursor-pointer"
          >
            {result ? "Close" : "Cancel"}
          </button>
          {!result && (
            <button
              onClick={runApply}
              disabled={applying}
              className="h-8 px-4 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] disabled:opacity-50 text-white text-[12px] font-medium cursor-pointer"
            >
              {applying ? "Writing..." : "Apply & Save"}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
