import { useEffect, useState } from "react";
import { Play, Square, Download, FolderOpen, CheckCircle2, XCircle } from "lucide-react";
import type {
  BatchProgressEvent,
  BatchRunReport,
  BatchScanItem,
  OutputOptions,
  StripPreset,
} from "../types/metadata";
import {
  api,
  buildCsvAuditReport,
  buildPresetPlan,
  formatBytes,
  onBatchProgress,
  pickFolder,
  pickSaveReportPath,
} from "../api/tauri";
import { RiskPills } from "./RiskPills";

interface BatchStudioProps {
  items: BatchScanItem[];
  outputOptions: OutputOptions;
  onChangeOutput: (o: OutputOptions) => void;
  onInspectItem: (path: string) => void;
}

export function BatchStudio({
  items,
  outputOptions,
  onChangeOutput,
  onInspectItem,
}: BatchStudioProps) {
  const [preset, setPreset] = useState<StripPreset>("strip_all_keep_icc");
  const [nuclearFmt, setNuclearFmt] = useState("png");
  const [running, setRunning] = useState(false);
  const [progress, setProgress] = useState<BatchProgressEvent | null>(null);
  const [report, setReport] = useState<BatchRunReport | null>(null);

  useEffect(() => {
    const p = onBatchProgress((ev) => setProgress(ev));
    return () => {
      void p.then((unlisten) => unlisten());
    };
  }, []);

  const startBatch = async () => {
    if (items.length === 0) return;
    setRunning(true);
    setReport(null);
    setProgress({ completed: 0, total: items.length, current_file: "", result: null });
    try {
      const plan = buildPresetPlan(preset, { nuclearFormat: nuclearFmt });
      const res = await api.runBatch(
        items.map((i) => i.path),
        plan,
        outputOptions
      );
      setReport(res);
    } finally {
      setRunning(false);
    }
  };

  const handleExport = async (kind: "json" | "csv") => {
    if (!report) return;
    const outPath = await pickSaveReportPath(`whatsmeta_audit.${kind}`, kind);
    if (!outPath) return;
    const content =
      kind === "json"
        ? JSON.stringify(report, null, 2)
        : buildCsvAuditReport(report.results);
    await api.exportAuditReport(outPath, content);
  };

  const pickDestDir = async () => {
    const dir = await pickFolder();
    if (dir) onChangeOutput({ ...outputOptions, output_dir: dir });
  };

  const pct =
    progress && progress.total > 0
      ? Math.round((progress.completed / progress.total) * 100)
      : 0;

  return (
    <div className="flex-1 flex flex-col overflow-hidden bg-[#191919]">
      {/* Batch Configuration Bar */}
      <div className="px-4 py-2.5 border-b border-[#323232] bg-[#202020] flex flex-wrap items-center justify-between gap-3 text-[12px]">
        <div className="flex flex-wrap items-center gap-3">
          <div className="flex items-center gap-2">
            <span className="text-[#969696]">Preset:</span>
            <select
              value={preset}
              onChange={(e) => setPreset(e.target.value as StripPreset)}
              className="h-7 rounded-[4px] bg-[#272727] border border-[#363636] px-2.5 text-[#f3f3f3]"
            >
              <option value="strip_all_keep_icc">Strip All Metadata (Keep ICC)</option>
              <option value="strip_strict_zero">Strict Zero (Strip ICC too)</option>
              <option value="strip_ai_only">Strip AI &amp; Stealth LSB Only</option>
              <option value="strip_privacy_location_only">Strip Privacy, GPS &amp; Zone.ID</option>
              <option value="nuclear_pixel_reencode">Nuclear Pixel Re-encode</option>
            </select>
          </div>

          {preset === "nuclear_pixel_reencode" && (
            <select
              value={nuclearFmt}
              onChange={(e) => setNuclearFmt(e.target.value)}
              className="h-7 rounded-[4px] bg-[#272727] border border-[#363636] px-2 text-[#f3f3f3]"
            >
              <option value="png">Target: PNG</option>
              <option value="webp">Target: WebP</option>
              <option value="jpeg">Target: JPEG</option>
              <option value="tiff">Target: TIFF</option>
            </select>
          )}

          <button
            onClick={pickDestDir}
            className="h-7 px-2.5 rounded-[4px] bg-[#272727] hover:bg-[#323232] border border-[#363636] text-[#f3f3f3] flex items-center gap-1.5 cursor-pointer"
          >
            <FolderOpen className="w-3.5 h-3.5 text-[#c8c8c8]" />
            {outputOptions.output_dir ? "Output: Custom Folder" : "Output: Next to Source (_clean)"}
          </button>

          <label className="flex items-center gap-1.5 text-[#f2b8b5] cursor-pointer">
            <input
              type="checkbox"
              checked={outputOptions.overwrite_in_place}
              onChange={(e) =>
                onChangeOutput({
                  ...outputOptions,
                  overwrite_in_place: e.target.checked,
                })
              }
              className="accent-[#0078d4]"
            />
            Overwrite Originals
          </label>
        </div>

        <div className="flex items-center gap-2">
          {report && (
            <>
              <button
                onClick={() => handleExport("csv")}
                className="h-7 px-2.5 rounded-[4px] bg-[#272727] hover:bg-[#323232] border border-[#363636] text-[#f3f3f3] flex items-center gap-1.5 cursor-pointer"
              >
                <Download className="w-3.5 h-3.5 text-[#c8c8c8]" />
                Export CSV
              </button>
              <button
                onClick={() => handleExport("json")}
                className="h-7 px-2.5 rounded-[4px] bg-[#272727] hover:bg-[#323232] border border-[#363636] text-[#f3f3f3] flex items-center gap-1.5 cursor-pointer"
              >
                <Download className="w-3.5 h-3.5 text-[#c8c8c8]" />
                Export JSON
              </button>
            </>
          )}

          {!running ? (
            <button
              onClick={startBatch}
              disabled={items.length === 0}
              className="h-7 px-3.5 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] disabled:opacity-40 text-white font-medium flex items-center gap-1.5 cursor-pointer"
            >
              <Play className="w-3.5 h-3.5" />
              Run Batch ({items.length})
            </button>
          ) : (
            <button
              onClick={() => api.cancelBatch()}
              className="h-7 px-3.5 rounded-[4px] bg-[#c42b1c] hover:bg-[#d13438] text-white font-medium flex items-center gap-1.5 cursor-pointer"
            >
              <Square className="w-3.5 h-3.5" />
              Cancel
            </button>
          )}
        </div>
      </div>

      {/* Linear Fluent Progress Strip */}
      {(running || report) && (
        <div className="px-4 py-2 border-b border-[#323232] bg-[#1e1e1e] space-y-1.5 text-[12px]">
          <div className="flex items-center justify-between">
            <span className="text-[#e0e0e0]">
              {running
                ? `Processing ${progress?.completed ?? 0} of ${progress?.total ?? items.length}...`
                : `Completed: ${report?.succeeded ?? 0} succeeded, ${report?.failed ?? 0} failed${report?.cancelled ? " (Cancelled)" : ""}`}
            </span>
            <span className="font-mono-tech text-[#969696]">
              {report ? "100%" : `${pct}%`}
            </span>
          </div>
          <div className="h-1 bg-[#323232] rounded-full overflow-hidden">
            <div
              className="h-full bg-[#0078d4] transition-all duration-150"
              style={{ width: `${report ? 100 : pct}%` }}
            />
          </div>
        </div>
      )}

      {/* Windows Explorer Details Queue Table */}
      <div className="flex-1 overflow-auto">
        <table className="w-full text-left border-collapse text-[12px]">
          <thead className="sticky top-0 bg-[#202020] border-b border-[#323232] text-[11px] text-[#969696] select-none">
            <tr>
              <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b]">Name</th>
              <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b] w-24">Format</th>
              <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b] w-24">Size</th>
              <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b] w-24">Tags</th>
              <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b]">Exposure Flags</th>
              <th className="py-1.5 px-3 font-medium">Status</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[#252525]">
            {items.map((item) => {
              const res = report?.results.find((r) => r.source_path === item.path);
              return (
                <tr
                  key={item.path}
                  onClick={() => onInspectItem(item.path)}
                  className="hover:bg-[#242424] cursor-pointer"
                >
                  <td className="py-1.5 px-3 border-r border-[#252525]">
                    <div className="font-medium text-[#f3f3f3]">{item.file_name}</div>
                    <div className="text-[10.5px] font-mono-tech text-[#848484] truncate max-w-md">
                      {item.path}
                    </div>
                  </td>
                  <td className="py-1.5 px-3 border-r border-[#252525] font-mono-tech text-[#c8c8c8]">
                    {item.detected_format}
                  </td>
                  <td className="py-1.5 px-3 border-r border-[#252525] text-[#c8c8c8]">
                    {formatBytes(item.byte_size)}
                  </td>
                  <td className="py-1.5 px-3 border-r border-[#252525] font-mono-tech text-[#c8c8c8]">
                    {item.risk_summary.total_metadata_tags}
                  </td>
                  <td className="py-1.5 px-3 border-r border-[#252525]">
                    <RiskPills risk={item.risk_summary} compact />
                  </td>
                  <td className="py-1.5 px-3">
                    {res ? (
                      res.success ? (
                        <div className="flex items-center gap-1.5 text-[#6ccb5f]">
                          <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                          <span>
                            {res.before_tag_count} → {res.after_tag_count} tags ({formatBytes(res.after_byte_size)})
                          </span>
                        </div>
                      ) : (
                        <div className="flex items-center gap-1.5 text-[#f28b82]">
                          <XCircle className="w-3.5 h-3.5 shrink-0" />
                          <span className="truncate max-w-xs">{res.error}</span>
                        </div>
                      )
                    ) : (
                      <span className="text-[#848484]">Ready</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </div>
  );
}
