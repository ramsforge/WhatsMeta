import { useEffect, useState } from "react";
import {
  X,
  RefreshCw,
  Download,
  RotateCcw,
  ShieldCheck,
  AlertTriangle,
  Settings2,
  CheckCircle2,
} from "lucide-react";
import type { UpdateStatusSnapshot, UpdaterSettings } from "../types/metadata";
import { api, formatBytes } from "../api/tauri";
import { BrandMark } from "./BrandMark";

interface UpdaterModalProps {
  snapshot: UpdateStatusSnapshot;
  onUpdateSnapshot: (s: UpdateStatusSnapshot) => void;
  onClose: () => void;
}

export function UpdaterModal({
  snapshot,
  onUpdateSnapshot,
  onClose,
}: UpdaterModalProps) {
  const [showSettings, setShowSettings] = useState(false);
  const [draftSettings, setDraftSettings] = useState<UpdaterSettings>(
    snapshot.settings
  );
  const [settingsErr, setSettingsErr] = useState<string | null>(null);
  const [savingSettings, setSavingSettings] = useState(false);

  useEffect(() => {
    setDraftSettings(snapshot.settings);
  }, [snapshot.settings]);

  const handleCheck = async () => {
    const res = await api.updaterCheckNow();
    onUpdateSnapshot(res);
  };

  const handleDownload = async () => {
    const res = await api.updaterDownloadNow();
    onUpdateSnapshot(res);
  };

  const handleSaveSettings = async () => {
    setSettingsErr(null);
    setSavingSettings(true);
    try {
      const res = await api.updaterUpdateSettings(draftSettings);
      onUpdateSnapshot(res);
      setShowSettings(false);
    } catch (e) {
      setSettingsErr(String(e));
    } finally {
      setSavingSettings(false);
    }
  };

  const rel = snapshot.available_release;
  const staged = snapshot.staged_update;
  const prog = snapshot.progress;

  const statusText = (() => {
    switch (snapshot.phase) {
      case "checking":
        return "Checking GitHub Releases...";
      case "up_to_date":
        return "WhatsMeta is up to date.";
      case "available":
        return `Update available: v${rel?.version ?? ""}`;
      case "downloading":
        return `Downloading v${rel?.version ?? ""}...`;
      case "verifying":
        return "Verifying SHA-256 hash & Authenticode signature...";
      case "ready_to_install":
        return `v${staged?.version ?? rel?.version ?? ""} verified and ready to install`;
      case "error":
        return "Update check or download encountered an error";
      default:
        return "Ready to check for updates";
    }
  })();

  const speedFormatted =
    prog && prog.speed_bytes_per_sec > 0
      ? `${formatBytes(prog.speed_bytes_per_sec)}/s`
      : "0 B/s";

  const notesText = staged?.release_notes ?? rel?.body ?? "";

  return (
    <div className="fixed inset-0 z-50 bg-black/65 flex items-center justify-center p-4">
      <div className="w-full max-w-2xl max-h-[86vh] rounded-[6px] border border-[#3d3d3d] bg-[#242424] shadow-2xl flex flex-col overflow-hidden">
        {/* Header */}
        <div className="px-4 py-3 bg-[#202020] border-b border-[#323232] flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <BrandMark size={18} />
            <span className="text-[13px] font-semibold text-[#f3f3f3]">
              WhatsMeta Updater
            </span>
          </div>
          <div className="flex items-center gap-1">
            <button
              onClick={() => setShowSettings((s) => !s)}
              title="Updater Settings"
              className={`p-1.5 rounded-[4px] cursor-pointer transition-colors ${
                showSettings
                  ? "bg-[#2f2f2f] text-[#f3f3f3]"
                  : "hover:bg-[#323232] text-[#969696] hover:text-[#f3f3f3]"
              }`}
            >
              <Settings2 className="w-4 h-4" />
            </button>
            <button
              onClick={onClose}
              className="p-1.5 rounded-[4px] hover:bg-[#323232] text-[#969696] hover:text-[#f3f3f3] cursor-pointer"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        <div className="p-4 overflow-y-auto space-y-4 flex-1 bg-[#191919]">
          {/* Version & Status Summary Strip */}
          <div className="rounded-[4px] border border-[#323232] bg-[#202020] p-4 flex flex-wrap items-center justify-between gap-4">
            <div className="flex items-center gap-3.5">
              <BrandMark size={40} />
              <div>
                <div className="text-[14px] font-semibold text-[#f3f3f3]">
                  {statusText}
                </div>
                <div className="text-[12px] text-[#969696] mt-0.5 flex flex-wrap items-center gap-2">
                  <span>
                    Installed: <strong className="font-mono-tech text-[#e0e0e0]">v{snapshot.current_version}</strong>
                  </span>
                  {(rel || staged) && (
                    <>
                      <span>→</span>
                      <span>
                        Latest:{" "}
                        <strong className="font-mono-tech text-[#60cdff]">
                          v{staged?.version ?? rel?.version}
                        </strong>
                      </span>
                    </>
                  )}
                  {snapshot.settings.last_checked_utc && (
                    <span className="text-[#808080]">
                      · Last checked {new Date(snapshot.settings.last_checked_utc).toLocaleTimeString()}
                    </span>
                  )}
                </div>
              </div>
            </div>

            <button
              onClick={handleCheck}
              disabled={snapshot.phase === "checking" || snapshot.phase === "downloading"}
              className="h-7 px-3 rounded-[4px] bg-[#2b2b2b] hover:bg-[#353535] disabled:opacity-50 border border-[#3c3c3c] text-[12px] text-[#f3f3f3] flex items-center gap-1.5 cursor-pointer"
            >
              <RefreshCw
                className={`w-3.5 h-3.5 ${snapshot.phase === "checking" ? "animate-spin" : ""}`}
              />
              <span>Check for Updates</span>
            </button>
          </div>

          {/* Error Banner */}
          {snapshot.last_error && (
            <div className="p-3 rounded-[4px] bg-[#2e1e1f] border border-[#523033] text-[12px] text-[#f2b8b5] flex items-start gap-2">
              <AlertTriangle className="w-4 h-4 text-[#f28b82] shrink-0 mt-0.5" />
              <div>
                <div>{snapshot.last_error}</div>
                {snapshot.rate_limit_reset_utc && (
                  <div className="text-[11px] text-[#d69894] mt-0.5">
                    GitHub rate limit resets at: {snapshot.rate_limit_reset_utc}
                  </div>
                )}
              </div>
            </div>
          )}

          {/* Live Download & Verification Progress */}
          {(snapshot.phase === "downloading" || snapshot.phase === "verifying") && (
            <div className="rounded-[4px] border border-[#323232] bg-[#202020] p-3.5 space-y-2 text-[12px]">
              <div className="flex items-center justify-between">
                <span className="text-[#e0e0e0]">
                  {snapshot.phase === "verifying"
                    ? "Verifying SHA-256 checksum & digital signature..."
                    : `Downloading ${rel?.installer_asset?.name ?? "installer"}`}
                </span>
                <span className="font-mono-tech text-[#60cdff]">
                  {prog ? `${prog.percent.toFixed(1)}% · ${speedFormatted}` : "Verifying..."}
                </span>
              </div>

              <div className="h-1.5 rounded-full bg-[#323232] overflow-hidden">
                <div
                  className="h-full bg-[#0078d4] transition-all duration-150"
                  style={{
                    width: `${snapshot.phase === "verifying" ? 100 : (prog?.percent ?? 0)}%`,
                  }}
                />
              </div>

              {prog && (
                <div className="flex items-center justify-between text-[11px] text-[#969696]">
                  <span>
                    {formatBytes(prog.bytes_downloaded)} / {formatBytes(prog.total_bytes)}
                  </span>
                  <button
                    onClick={() => void api.updaterCancelDownload()}
                    className="text-[#f28b82] hover:underline cursor-pointer"
                  >
                    Cancel Download
                  </button>
                </div>
              )}
            </div>
          )}

          {/* Verified & Ready Banner */}
          {staged && snapshot.phase === "ready_to_install" && (
            <div className="rounded-[4px] border border-[#355237] bg-[#1f2c20] p-3 space-y-1.5 text-[12px]">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 font-semibold text-[#bfe3bf]">
                  <ShieldCheck className="w-4 h-4 text-[#6ccb5f]" />
                  <span>Verified Update Ready: v{staged.version}</span>
                </div>
                <span className="font-mono-tech text-[11px] text-[#9ed998]">
                  {staged.signature_status.kind === "trusted"
                    ? "SHA-256 + Signed & Trusted"
                    : "SHA-256 Verified (Unsigned Release)"}
                </span>
              </div>
              <div className="font-mono-tech text-[11px] text-[#9bc59c] truncate">
                SHA-256: {staged.actual_sha256}
              </div>
              <div className="text-[11.5px] text-[#c8e0c9]">
                Click <strong>Restart &amp; Update</strong> below to apply now, or continue your work — the update will apply cleanly when you close WhatsMeta.
              </div>
            </div>
          )}

          {/* Updater Settings Panel */}
          {showSettings && (
            <div className="rounded-[4px] border border-[#363636] bg-[#202020] p-3.5 space-y-2.5 text-[12px]">
              <div className="text-[11px] font-semibold uppercase tracking-wide text-[#969696]">
                Distribution &amp; Policy Settings
              </div>
              <div>
                <label className="block text-[11px] text-[#969696] mb-1">
                  GitHub Repository (owner/repo)
                </label>
                <input
                  value={draftSettings.github_repo}
                  onChange={(e) =>
                    setDraftSettings({ ...draftSettings, github_repo: e.target.value })
                  }
                  placeholder="ramsforge/WhatsMeta"
                  className="w-full h-7 rounded-[4px] bg-[#191919] border border-[#363636] focus:border-[#60cdff] px-2.5 font-mono-tech text-[12px] text-[#f3f3f3] outline-none"
                />
              </div>

              <label className="flex items-center gap-2 text-[#e0e0e0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={draftSettings.auto_check}
                  onChange={(e) =>
                    setDraftSettings({ ...draftSettings, auto_check: e.target.checked })
                  }
                  className="accent-[#0078d4]"
                />
                Automatically check for updates on startup
              </label>

              <label className="flex items-center gap-2 text-[#e0e0e0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={draftSettings.auto_download_background}
                  onChange={(e) =>
                    setDraftSettings({
                      ...draftSettings,
                      auto_download_background: e.target.checked,
                    })
                  }
                  className="accent-[#0078d4]"
                />
                Download verified updates silently in the background
              </label>

              <label className="flex items-center gap-2 text-[#e0e0e0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={draftSettings.include_prereleases}
                  onChange={(e) =>
                    setDraftSettings({
                      ...draftSettings,
                      include_prereleases: e.target.checked,
                    })
                  }
                  className="accent-[#0078d4]"
                />
                Include prerelease / beta builds
              </label>

              <label className="flex items-center gap-2 text-[#e0e0e0] cursor-pointer">
                <input
                  type="checkbox"
                  checked={draftSettings.require_signed}
                  onChange={(e) =>
                    setDraftSettings({
                      ...draftSettings,
                      require_signed: e.target.checked,
                    })
                  }
                  className="accent-[#0078d4]"
                />
                Require trusted Windows Authenticode signature (blocks unsigned builds)
              </label>

              {settingsErr && (
                <div className="text-[11.5px] text-[#f28b82]">{settingsErr}</div>
              )}

              <div className="flex justify-end gap-2 pt-1">
                <button
                  onClick={() => setShowSettings(false)}
                  className="h-7 px-3 rounded-[4px] bg-[#2b2b2b] hover:bg-[#353535] text-[12px] text-[#e0e0e0] cursor-pointer"
                >
                  Cancel
                </button>
                <button
                  onClick={handleSaveSettings}
                  disabled={savingSettings}
                  className="h-7 px-3 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium cursor-pointer"
                >
                  Save Settings
                </button>
              </div>
            </div>
          )}

          {/* Release Notes / Changelog */}
          {(rel || staged) && (
            <div className="rounded-[4px] border border-[#323232] bg-[#202020] overflow-hidden">
              <div className="px-3 py-2 bg-[#252525] border-b border-[#323232] flex items-center justify-between text-[11px] text-[#969696]">
                <span className="font-semibold uppercase tracking-wide">
                  Release Notes — {rel?.name || `v${staged?.version}`}
                </span>
                {rel?.published_at && (
                  <span>{new Date(rel.published_at).toLocaleDateString()}</span>
                )}
              </div>
              <div className="p-3.5 max-h-56 overflow-y-auto bg-[#191919] text-[12px] text-[#d4d4d4] space-y-1.5">
                {notesText.trim() ? (
                  <ReleaseNotesBody markdown={notesText} />
                ) : (
                  <span className="text-[#848484]">
                    No release notes provided for this version.
                  </span>
                )}
              </div>
            </div>
          )}

          {snapshot.phase === "up_to_date" && !rel && (
            <div className="p-4 rounded-[4px] border border-[#323232] bg-[#202020] text-[12px] text-[#c8c8c8] flex items-center gap-2">
              <CheckCircle2 className="w-4 h-4 text-[#6ccb5f] shrink-0" />
              <span>
                You are running the latest stable release from{" "}
                <span className="font-mono-tech text-[#f3f3f3]">
                  {snapshot.settings.github_repo}
                </span>
                .
              </span>
            </div>
          )}
        </div>

        {/* Footer Actions */}
        <div className="px-4 py-3 border-t border-[#323232] bg-[#202020] flex items-center justify-between gap-2">
          <div className="text-[11px] text-[#848484] font-mono-tech truncate">
            Source: github.com/{snapshot.settings.github_repo}
          </div>

          <div className="flex items-center gap-2 shrink-0">
            {staged && snapshot.phase === "ready_to_install" && (
              <>
                <button
                  onClick={() => void api.updaterClearStaged()}
                  className="h-8 px-3 rounded-[4px] bg-[#2b2b2b] hover:bg-[#353535] border border-[#3d3d3d] text-[12px] text-[#c8c8c8] cursor-pointer"
                >
                  Discard Staged
                </button>
                <button
                  onClick={() => void api.updaterRestartAndApply()}
                  className="h-8 px-4 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                  Restart &amp; Update
                </button>
              </>
            )}

            {rel && snapshot.phase === "available" && (
              <button
                onClick={handleDownload}
                className="h-8 px-4 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
              >
                <Download className="w-3.5 h-3.5" />
                Download &amp; Verify Update
              </button>
            )}

            <button
              onClick={onClose}
              className="h-8 px-4 rounded-[4px] bg-[#2d2d2d] hover:bg-[#383838] border border-[#3d3d3d] text-[12px] font-medium text-[#f3f3f3] cursor-pointer"
            >
              Close
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function ReleaseNotesBody({ markdown }: { markdown: string }) {
  const lines = markdown.split(/\r?\n/);
  return (
    <div className="space-y-1">
      {lines.map((raw, idx) => {
        const line = raw.trim();
        if (!line) return <div key={idx} className="h-1.5" />;
        if (line.startsWith("### ")) {
          return (
            <div key={idx} className="text-[12.5px] font-semibold text-[#f3f3f3] pt-1.5">
              {line.slice(4)}
            </div>
          );
        }
        if (line.startsWith("## ") || line.startsWith("# ")) {
          return (
            <div key={idx} className="text-[13px] font-semibold text-[#f3f3f3] pt-2">
              {line.replace(/^#+\s*/, "")}
            </div>
          );
        }
        if (line.startsWith("- ") || line.startsWith("* ")) {
          return (
            <div key={idx} className="pl-3 flex items-start gap-2 text-[#d4d4d4]">
              <span className="text-[#60cdff] select-none">•</span>
              <span>{line.slice(2)}</span>
            </div>
          );
        }
        return (
          <p key={idx} className="text-[#c8c8c8] leading-relaxed">
            {line}
          </p>
        );
      })}
    </div>
  );
}
