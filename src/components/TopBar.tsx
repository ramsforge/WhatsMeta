import {
  FolderOpen,
  FilePlus,
  Eraser,
  Sparkles,
  Shield,
  Flame,
  Save,
  Trash2,
  PanelRight,
  Copy,
  Check,
  RotateCcw,
  Lock,
  Info,
} from "lucide-react";
import { useState } from "react";
import type { StripPreset } from "../types/metadata";

interface TopBarProps {
  activeFilePath: string | null;
  hasActiveFile: boolean;
  queueCount: number;
  viewMode: "single" | "batch";
  detailsOpen: boolean;
  pendingEditCount: number;
  onSetViewMode: (m: "single" | "batch") => void;
  onToggleDetails: () => void;
  onOpenAbout: () => void;
  onOpenFiles: () => void;
  onOpenFolder: () => void;
  onClearQueue: () => void;
  onTriggerPreset: (preset: StripPreset) => void;
  onReviewCustomEdits: () => void;
  onDiscardEdits: () => void;
}

export function TopBar({
  activeFilePath,
  hasActiveFile,
  queueCount,
  viewMode,
  detailsOpen,
  pendingEditCount,
  onSetViewMode,
  onToggleDetails,
  onOpenAbout,
  onOpenFiles,
  onOpenFolder,
  onClearQueue,
  onTriggerPreset,
  onReviewCustomEdits,
  onDiscardEdits,
}: TopBarProps) {
  const [copiedPath, setCopiedPath] = useState(false);

  const copyPath = () => {
    if (!activeFilePath) return;
    navigator.clipboard.writeText(activeFilePath);
    setCopiedPath(true);
    setTimeout(() => setCopiedPath(false), 1400);
  };

  return (
    <header className="bg-[#202020] border-b border-[#323232] shrink-0 select-none">
      {/* Row 1: Navigation Switcher & Address Bar (seamlessly below title strip) */}
      <div className="h-9 px-3 flex items-center gap-2 border-b border-[#2b2b2b]">
        {queueCount > 0 && (
          <div className="flex items-center bg-[#191919] border border-[#323232] rounded-[4px] p-0.5 text-[12px]">
            <button
              onClick={() => onSetViewMode("single")}
              className={`px-2.5 py-0.5 rounded-[3px] cursor-pointer transition-colors ${
                viewMode === "single"
                  ? "bg-[#2f2f2f] text-[#f3f3f3] font-medium"
                  : "text-[#969696] hover:text-[#f3f3f3]"
              }`}
            >
              Inspector
            </button>
            <button
              onClick={() => onSetViewMode("batch")}
              className={`px-2.5 py-0.5 rounded-[3px] cursor-pointer transition-colors ${
                viewMode === "batch"
                  ? "bg-[#2f2f2f] text-[#f3f3f3] font-medium"
                  : "text-[#969696] hover:text-[#f3f3f3]"
              }`}
            >
              Batch ({queueCount})
            </button>
          </div>
        )}

        {/* Explorer-style Address / Path Bar */}
        <div className="flex-1 min-w-0 h-7 bg-[#272727] border border-[#363636] rounded-[4px] px-2.5 flex items-center justify-between gap-2">
          <span className="font-mono-tech text-[11.5px] text-[#d4d4d4] truncate">
            {activeFilePath ?? "No file selected — Open files or drop images anywhere"}
          </span>
          {activeFilePath && (
            <button
              onClick={copyPath}
              className="p-0.5 rounded-[3px] hover:bg-[#353535] text-[#969696] hover:text-[#f3f3f3] cursor-pointer shrink-0"
              title="Copy full path"
            >
              {copiedPath ? (
                <Check className="w-3.5 h-3.5 text-[#6ccb5f]" />
              ) : (
                <Copy className="w-3.5 h-3.5" />
              )}
            </button>
          )}
        </div>

        {hasActiveFile && viewMode === "single" && (
          <button
            onClick={onToggleDetails}
            className={`h-7 px-2.5 rounded-[4px] text-[12px] flex items-center gap-1.5 border cursor-pointer transition-colors ${
              detailsOpen
                ? "bg-[#2d2d2d] border-[#3d3d3d] text-[#f3f3f3]"
                : "bg-transparent border-transparent hover:bg-[#2a2a2a] text-[#c8c8c8]"
            }`}
            title="Toggle File Details & Preview Pane"
          >
            <PanelRight className="w-3.5 h-3.5" />
            <span>Details</span>
          </button>
        )}

        <button
          onClick={onOpenAbout}
          className="h-7 w-7 rounded-[4px] hover:bg-[#2a2a2a] text-[#c8c8c8] hover:text-[#f3f3f3] flex items-center justify-center cursor-pointer transition-colors shrink-0"
          title="About WhatsMeta"
        >
          <Info className="w-3.5 h-3.5" />
        </button>
      </div>

      {/* Row 2: Explorer / Visual Studio Command Toolbar */}
      <div className="h-10 px-3 flex items-center justify-between gap-2 overflow-x-auto">
        <div className="flex items-center gap-1">
          <ToolbarButton
            icon={<FilePlus className="w-3.5 h-3.5" />}
            label="Open Files"
            onClick={onOpenFiles}
            title="Open image files (Ctrl+O)"
          />
          <ToolbarButton
            icon={<FolderOpen className="w-3.5 h-3.5" />}
            label="Open Folder"
            onClick={onOpenFolder}
            title="Scan folder recursively for batch or inspection (Ctrl+Shift+O)"
          />
          {queueCount > 0 && (
            <ToolbarButton
              icon={<Trash2 className="w-3.5 h-3.5" />}
              label="Clear"
              onClick={onClearQueue}
              title="Clear loaded queue"
            />
          )}

          {hasActiveFile && viewMode === "single" && (
            <>
              <div className="w-px h-5 bg-[#343434] mx-1.5" />

              <button
                onClick={() => onTriggerPreset("strip_all_keep_icc")}
                className="h-7 px-3 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] active:bg-[#006cbe] text-white text-[12px] font-medium flex items-center gap-1.5 cursor-pointer transition-colors whitespace-nowrap"
                title="Remove all metadata, AI tags, Stealth LSB, thumbnails, trailing bytes, and Zone.Identifier (preserves ICC)"
              >
                <Eraser className="w-3.5 h-3.5" />
                <span>Strip All (Keep ICC)</span>
              </button>

              <ToolbarButton
                icon={<Sparkles className="w-3.5 h-3.5" />}
                label="Strip AI Only"
                onClick={() => onTriggerPreset("strip_ai_only")}
                title="Remove A1111, ComfyUI, NovelAI, InvokeAI, Midjourney, C2PA, DigitalSourceType & Stealth LSB"
              />
              <ToolbarButton
                icon={<Shield className="w-3.5 h-3.5" />}
                label="Strip Privacy"
                onClick={() => onTriggerPreset("strip_privacy_location_only")}
                title="Remove GPS coordinates, serials, owner/author fields, thumbnails & Zone.Identifier"
              />
              <ToolbarButton
                icon={<Lock className="w-3.5 h-3.5" />}
                label="Strict Zero"
                onClick={() => onTriggerPreset("strip_strict_zero")}
                title="Remove 100% of metadata including ICC color profile"
              />
              <ToolbarButton
                icon={<Flame className="w-3.5 h-3.5" />}
                label="Pixel Re-encode"
                onClick={() => onTriggerPreset("nuclear_pixel_reencode")}
                title="Nuclear re-encode from raw pixels only (destroys container & LSB quirks)"
              />
            </>
          )}
        </div>

        {hasActiveFile && viewMode === "single" && pendingEditCount > 0 && (
          <div className="flex items-center gap-1.5 shrink-0">
            <button
              onClick={onDiscardEdits}
              className="h-7 px-2.5 rounded-[4px] bg-[#272727] hover:bg-[#323232] border border-[#3a3a3a] text-[12px] text-[#c8c8c8] flex items-center gap-1.5 cursor-pointer"
              title="Discard staged tag/chunk edits"
            >
              <RotateCcw className="w-3.5 h-3.5" />
              <span>Discard</span>
            </button>
            <button
              onClick={onReviewCustomEdits}
              className="h-7 px-3 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
              title="Review staged changes and write file (Ctrl+S)"
            >
              <Save className="w-3.5 h-3.5" />
              <span>Save Changes ({pendingEditCount})</span>
            </button>
          </div>
        )}
      </div>
    </header>
  );
}

function ToolbarButton({
  icon,
  label,
  onClick,
  title,
}: {
  icon: React.ReactNode;
  label: string;
  onClick: () => void;
  title?: string;
}) {
  return (
    <button
      onClick={onClick}
      title={title}
      className="h-7 px-2.5 rounded-[4px] hover:bg-[#2d2d2d] active:bg-[#262626] text-[12px] text-[#e0e0e0] flex items-center gap-1.5 cursor-pointer transition-colors whitespace-nowrap"
    >
      <span className="text-[#c8c8c8]">{icon}</span>
      <span>{label}</span>
    </button>
  );
}
