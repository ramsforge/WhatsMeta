import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, CheckCircle2, AlertTriangle, Play, Trash2 } from "lucide-react";

interface LaunchConfig {
  mode: "install" | "update" | "uninstall";
  version: string;
  default_install_dir: string;
  target_dir: string | null;
  wait_pid: number | null;
  relaunch: boolean;
  silent: boolean;
  from_version: string | null;
  to_version: string | null;
}

interface InstallProgress {
  percent: number;
  stage: string;
  detail: string;
}

interface InstallResult {
  success: boolean;
  install_dir: string;
  exe_path: string;
  rolled_back: boolean;
  error: string | null;
}

type Phase = "ready" | "working" | "done" | "error";

export default function App() {
  const [config, setConfig] = useState<LaunchConfig | null>(null);
  const [installDir, setInstallDir] = useState("");
  const [desktopShortcut, setDesktopShortcut] = useState(true);
  const [keepUserData, setKeepUserData] = useState(true);
  const [phase, setPhase] = useState<Phase>("ready");
  const [progress, setProgress] = useState<InstallProgress>({
    percent: 0,
    stage: "Ready",
    detail: "",
  });
  const [result, setResult] = useState<InstallResult | null>(null);
  const [uninstallMsg, setUninstallMsg] = useState<string | null>(null);

  const runInstallOrUpdate = async (
    dir: string,
    shortcut: boolean,
    isUpdate: boolean,
    pid: number | null,
    ver: string,
    relaunchAfter: boolean
  ) => {
    setPhase("working");
    setResult(null);
    setProgress({
      percent: 2,
      stage: isUpdate ? "Preparing update..." : "Preparing installation...",
      detail: dir,
    });
    try {
      const res = await invoke<InstallResult>("start_install", {
        targetDir: dir,
        createDesktopShortcut: shortcut,
        isUpdate,
        waitPid: pid,
        version: ver,
      });
      setResult(res);
      if (res.success) {
        setPhase("done");
        if (isUpdate && relaunchAfter) {
          await invoke("launch_installed_app", { exePath: res.exe_path });
          await getCurrentWindow().close();
        }
      } else {
        setPhase("error");
      }
    } catch (e) {
      setResult({
        success: false,
        install_dir: dir,
        exe_path: "",
        rolled_back: false,
        error: String(e),
      });
      setPhase("error");
    }
  };

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<InstallProgress>("installer://progress", (e) => {
      setProgress(e.payload);
    }).then((fn) => {
      unlisten = fn;
    });

    void invoke<LaunchConfig>("get_launch_config").then((cfg) => {
      setConfig(cfg);
      const initialDir = cfg.target_dir ?? cfg.default_install_dir;
      setInstallDir(initialDir);
      if (cfg.mode === "update") {
        void runInstallOrUpdate(
          initialDir,
          false,
          true,
          cfg.wait_pid,
          cfg.to_version ?? cfg.version,
          cfg.relaunch
        );
      }
    });

    return () => {
      unlisten?.();
    };
  }, []);

  const handleBrowse = async () => {
    const picked = await open({
      directory: true,
      multiple: false,
      title: "Choose WhatsMeta Installation Folder",
    });
    if (typeof picked === "string" && picked.trim()) {
      const clean = picked.endsWith("WhatsMeta") ? picked : `${picked.replace(/\\+$/, "")}\\WhatsMeta`;
      setInstallDir(clean);
    }
  };

  const handleLaunch = async () => {
    if (!result?.exe_path) return;
    await invoke("launch_installed_app", { exePath: result.exe_path });
    await getCurrentWindow().close();
  };

  const handleUninstall = async () => {
    if (!config) return;
    setPhase("working");
    setProgress({ percent: 45, stage: "Removing WhatsMeta files & shortcuts...", detail: installDir });
    try {
      await invoke("start_uninstall", {
        targetDir: installDir,
        keepUserData,
      });
      setPhase("done");
      setUninstallMsg("WhatsMeta has been uninstalled.");
    } catch (e) {
      setPhase("error");
      setUninstallMsg(String(e));
    }
  };

  const handleTitleMouseDown = (e: React.MouseEvent) => {
    if (e.buttons !== 1) return;
    void getCurrentWindow().startDragging();
  };

  const displayVersion = config?.to_version ?? config?.version ?? "0.1.0";

  return (
    <div className="h-screen w-screen flex flex-col bg-[#191919] text-[#f3f3f3] border border-[#323232] overflow-hidden">
      {/* Seamless Discord/Windows 11 Title Bar */}
      <div
        onMouseDown={handleTitleMouseDown}
        className="h-8 bg-[#202020] flex items-center justify-between shrink-0"
      >
        <div className="px-3 flex items-center gap-2 pointer-events-none">
          <BrandIcon size={14} />
          <span className="text-[11.5px] font-medium text-[#b8b8b8]">
            {config?.mode === "update"
              ? "WhatsMeta Updater"
              : config?.mode === "uninstall"
                ? "WhatsMeta Uninstall"
                : "WhatsMeta Setup"}
          </span>
        </div>

        <div
          className="flex items-center h-full shrink-0"
          onMouseDown={(e) => e.stopPropagation()}
        >
          <button
            type="button"
            onClick={() => void getCurrentWindow().minimize()}
            aria-label="Minimize"
            className="w-[46px] h-full flex items-center justify-center text-[#c8c8c8] hover:bg-[#2d2d2d] transition-colors"
          >
            <svg width="10" height="10" viewBox="0 0 10 10">
              <line x1="1" y1="5" x2="9" y2="5" stroke="currentColor" strokeWidth="1.1" />
            </svg>
          </button>
          <button
            type="button"
            onClick={() => void getCurrentWindow().close()}
            disabled={phase === "working"}
            aria-label="Close"
            className="w-[46px] h-full flex items-center justify-center text-[#c8c8c8] hover:bg-[#c42b1c] hover:text-white disabled:opacity-35 transition-colors"
          >
            <svg width="10" height="10" viewBox="0 0 10 10">
              <path d="M2 2L8 8M8 2L2 8" stroke="currentColor" strokeWidth="1.15" />
            </svg>
          </button>
        </div>
      </div>

      {/* Main Single-Window Content */}
      <div className="flex-1 flex flex-col justify-between p-6 bg-[#191919]">
        {/* Brand Header */}
        <div className="flex items-center justify-between gap-4 pb-5 border-b border-[#2b2b2b]">
          <div className="flex items-center gap-4">
            <div className="p-2 rounded-[6px] bg-[#202020] border border-[#323232]">
              <BrandIcon size={44} />
            </div>
            <div>
              <div className="flex items-center gap-2.5">
                <h1 className="text-[18px] font-semibold tracking-tight text-[#f3f3f3]">
                  WhatsMeta
                </h1>
                <span className="px-2 py-0.5 rounded-[4px] bg-[#242424] border border-[#363636] font-mono-tech text-[11px] text-[#60cdff]">
                  v{displayVersion}
                </span>
              </div>
              <p className="text-[12px] text-[#969696] mt-0.5">
                Forensic Image &amp; AI Metadata Inspector, Editor, and Sanitizer
              </p>
            </div>
          </div>
        </div>

        {/* Center Body */}
        <div className="my-auto py-4 space-y-4">
          {config?.mode === "uninstall" ? (
            phase === "ready" ? (
              <div className="space-y-3">
                <p className="text-[13px] text-[#d4d4d4]">
                  Remove WhatsMeta from <span className="font-mono-tech text-[#f3f3f3]">{installDir}</span>?
                </p>
                <label className="flex items-center gap-2 text-[12px] text-[#c8c8c8] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={keepUserData}
                    onChange={(e) => setKeepUserData(e.target.checked)}
                    className="accent-[#0078d4]"
                  />
                  Preserve user updater settings and preferences
                </label>
              </div>
            ) : phase === "done" ? (
              <div className="p-3.5 rounded-[4px] bg-[#1f2c20] border border-[#355237] text-[12.5px] text-[#bfe3bf] flex items-center gap-2.5">
                <CheckCircle2 className="w-4 h-4 text-[#6ccb5f] shrink-0" />
                <span>{uninstallMsg}</span>
              </div>
            ) : (
              <ProgressBlock progress={progress} />
            )
          ) : phase === "ready" ? (
            <div className="space-y-4">
              <div>
                <label className="block text-[11.5px] font-medium text-[#969696] mb-1.5">
                  Installation Directory
                </label>
                <div className="flex items-center gap-2">
                  <input
                    value={installDir}
                    onChange={(e) => setInstallDir(e.target.value)}
                    className="flex-1 h-8 rounded-[4px] bg-[#202020] border border-[#363636] focus:border-[#60cdff] px-3 font-mono-tech text-[12px] text-[#f3f3f3] outline-none"
                  />
                  <button
                    onClick={() => void handleBrowse()}
                    className="h-8 px-3 rounded-[4px] bg-[#272727] hover:bg-[#323232] border border-[#3c3c3c] text-[12px] text-[#f3f3f3] flex items-center gap-1.5 cursor-pointer"
                  >
                    <FolderOpen className="w-3.5 h-3.5 text-[#c8c8c8]" />
                    Browse...
                  </button>
                </div>
              </div>

              <div className="space-y-2 pt-1">
                <label className="flex items-center gap-2 text-[12.5px] text-[#e0e0e0] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={desktopShortcut}
                    onChange={(e) => setDesktopShortcut(e.target.checked)}
                    className="accent-[#0078d4]"
                  />
                  Create a Desktop shortcut
                </label>
                <div className="text-[11.5px] text-[#848484]">
                  Includes bundled ExifTool v13.71 engine, Start Menu entry, and Windows Apps registration.
                </div>
              </div>
            </div>
          ) : phase === "working" ? (
            <ProgressBlock progress={progress} />
          ) : phase === "done" && result ? (
            <div className="p-4 rounded-[4px] bg-[#1f2c20] border border-[#355237] space-y-1.5">
              <div className="flex items-center gap-2 text-[13px] font-semibold text-[#bfe3bf]">
                <CheckCircle2 className="w-4 h-4 text-[#6ccb5f] shrink-0" />
                <span>
                  {config?.mode === "update"
                    ? `WhatsMeta updated to v${displayVersion}`
                    : "WhatsMeta installed successfully"}
                </span>
              </div>
              <div className="font-mono-tech text-[11px] text-[#9bc59c] truncate">
                {result.install_dir}
              </div>
            </div>
          ) : (
            <div className="p-4 rounded-[4px] bg-[#2e1e1f] border border-[#523033] space-y-1.5">
              <div className="flex items-center gap-2 text-[13px] font-semibold text-[#f28b82]">
                <AlertTriangle className="w-4 h-4 shrink-0" />
                <span>
                  {config?.mode === "update" ? "Update Failed" : "Installation Failed"}
                </span>
              </div>
              <div className="text-[12px] text-[#f2b8b5]">
                {result?.error ?? uninstallMsg ?? "An unexpected error occurred."}
              </div>
              {result?.rolled_back && (
                <div className="text-[11.5px] text-[#d69894]">
                  Previous version was automatically restored from rollback backup.
                </div>
              )}
            </div>
          )}
        </div>

        {/* Footer Action Bar */}
        <div className="pt-4 border-t border-[#2b2b2b] flex items-center justify-between">
          <span className="text-[11px] text-[#848484]">
            {phase === "working"
              ? "Please wait while files are written..."
              : "Per-user installation · Preserves existing settings"}
          </span>

          <div className="flex items-center gap-2">
            {config?.mode === "uninstall" ? (
              phase === "ready" ? (
                <>
                  <button
                    onClick={() => void getCurrentWindow().close()}
                    className="h-8 px-4 rounded-[4px] bg-[#272727] hover:bg-[#323232] border border-[#3c3c3c] text-[12px] cursor-pointer"
                  >
                    Cancel
                  </button>
                  <button
                    onClick={() => void handleUninstall()}
                    className="h-8 px-4 rounded-[4px] bg-[#c42b1c] hover:bg-[#d13438] text-white text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                    Uninstall WhatsMeta
                  </button>
                </>
              ) : (
                <button
                  onClick={() => void getCurrentWindow().close()}
                  disabled={phase === "working"}
                  className="h-8 px-4 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] disabled:opacity-40 text-white text-[12px] font-medium cursor-pointer"
                >
                  Close
                </button>
              )
            ) : phase === "ready" ? (
              <button
                onClick={() =>
                  void runInstallOrUpdate(
                    installDir,
                    desktopShortcut,
                    false,
                    null,
                    displayVersion,
                    false
                  )
                }
                disabled={!installDir.trim()}
                className="h-9 px-6 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] active:bg-[#006cbe] disabled:opacity-40 text-white text-[13px] font-medium cursor-pointer transition-colors"
              >
                Install WhatsMeta
              </button>
            ) : phase === "done" ? (
              <>
                <button
                  onClick={() => void getCurrentWindow().close()}
                  className="h-8 px-4 rounded-[4px] bg-[#272727] hover:bg-[#323232] border border-[#3c3c3c] text-[12px] cursor-pointer"
                >
                  Close
                </button>
                <button
                  onClick={() => void handleLaunch()}
                  className="h-8 px-4 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
                >
                  <Play className="w-3.5 h-3.5 fill-current" />
                  Launch WhatsMeta
                </button>
              </>
            ) : phase === "error" ? (
              <>
                <button
                  onClick={() => void getCurrentWindow().close()}
                  className="h-8 px-4 rounded-[4px] bg-[#272727] hover:bg-[#323232] border border-[#3c3c3c] text-[12px] cursor-pointer"
                >
                  Close
                </button>
                <button
                  onClick={() =>
                    void runInstallOrUpdate(
                      installDir,
                      desktopShortcut,
                      config?.mode === "update",
                      config?.wait_pid ?? null,
                      displayVersion,
                      config?.relaunch ?? false
                    )
                  }
                  className="h-8 px-4 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium cursor-pointer"
                >
                  Retry
                </button>
              </>
            ) : null}
          </div>
        </div>
      </div>
    </div>
  );
}

function ProgressBlock({ progress }: { progress: InstallProgress }) {
  return (
    <div className="space-y-2.5">
      <div className="flex items-center justify-between text-[12.5px]">
        <span className="font-medium text-[#f3f3f3]">{progress.stage}</span>
        <span className="font-mono-tech text-[#60cdff]">
          {Math.round(progress.percent)}%
        </span>
      </div>
      <div className="h-2 rounded-full bg-[#2d2d2d] overflow-hidden">
        <div
          className="h-full bg-[#0078d4] transition-all duration-150"
          style={{ width: `${Math.max(2, progress.percent)}%` }}
        />
      </div>
      <div className="font-mono-tech text-[11px] text-[#848484] truncate">
        {progress.detail || "\u00A0"}
      </div>
    </div>
  );
}

function BrandIcon({ size = 20 }: { size?: number }) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width={size} height={size} fill="none">
      <path d="M32 16H160L208 64V224H32V16Z" fill="#CFC6B6" />
      <rect x="64" y="64" width="112" height="64" fill="#2D2F31" />
      <rect x="80" y="80" width="48" height="32" fill="#EFEAE0" />
      <rect x="144" y="80" width="16" height="32" fill="#B55D45" />
      <rect x="64" y="144" width="112" height="16" fill="#2D2F31" />
      <rect x="64" y="176" width="80" height="16" fill="#2D2F31" />
      <rect x="160" y="176" width="16" height="16" fill="#B55D45" />
    </svg>
  );
}
