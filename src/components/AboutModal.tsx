import { X } from "lucide-react";
import type { EngineHealth } from "../types/metadata";
import { BrandMark } from "./BrandMark";

interface AboutModalProps {
  health: EngineHealth | null;
  onOpenUpdates: () => void;
  onClose: () => void;
}

export function AboutModal({ health, onOpenUpdates, onClose }: AboutModalProps) {
  return (
    <div className="fixed inset-0 z-50 bg-black/65 flex items-center justify-center p-4">
      <div className="w-full max-w-md rounded-[6px] border border-[#3d3d3d] bg-[#242424] shadow-2xl overflow-hidden">
        <div className="px-4 py-3 bg-[#202020] border-b border-[#323232] flex items-center justify-between">
          <span className="text-[13px] font-semibold text-[#f3f3f3]">About WhatsMeta</span>
          <button
            onClick={onClose}
            className="p-1 rounded-[4px] hover:bg-[#323232] text-[#969696] hover:text-[#f3f3f3] cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-4 bg-[#1e1e1e]">
          <div className="flex items-center gap-4">
            <div className="p-2 rounded-[6px] bg-[#252525] border border-[#343434]">
              <BrandMark size={56} />
            </div>
            <div>
              <h2 className="text-[16px] font-semibold text-[#f3f3f3]">WhatsMeta</h2>
              <div className="text-[12px] text-[#969696]">Version 0.1.0 (x64 Windows)</div>
              <p className="text-[12px] text-[#c8c8c8] mt-1">
                Native forensic image &amp; AI metadata inspector, editor, and sanitizer.
              </p>
            </div>
          </div>

          <div className="border border-[#323232] rounded-[4px] bg-[#202020] text-[12px]">
            <table className="w-full text-left border-collapse">
              <tbody className="divide-y divide-[#2a2a2a]">
                <tr>
                  <td className="py-1.5 px-3 text-[#969696] w-36">ExifTool Engine</td>
                  <td className="py-1.5 px-3 text-[#e0e0e0] font-mono-tech">
                    {health?.exiftool_available
                      ? `v${health.exiftool_version ?? "?"} (Bundled)`
                      : "Unavailable"}
                  </td>
                </tr>
                <tr>
                  <td className="py-1.5 px-3 text-[#969696]">Provenance Engine</td>
                  <td className="py-1.5 px-3 text-[#e0e0e0]">
                    C2PA / JUMBF ({health?.c2pa_enabled ? "Enabled" : "Disabled"})
                  </td>
                </tr>
                <tr>
                  <td className="py-1.5 px-3 text-[#969696]">Steganography</td>
                  <td className="py-1.5 px-3 text-[#e0e0e0]">
                    Stealth PNGInfo Alpha / RGB LSB Scanner
                  </td>
                </tr>
                <tr>
                  <td className="py-1.5 px-3 text-[#969696]">OS Forensics</td>
                  <td className="py-1.5 px-3 text-[#e0e0e0]">
                    NTFS Alternate Data Streams ({health?.ntfs_ads_supported ? "Active" : "N/A"})
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <div className="px-4 py-3 border-t border-[#323232] bg-[#202020] flex justify-between items-center">
          <button
            onClick={() => {
              onClose();
              onOpenUpdates();
            }}
            className="h-8 px-3 rounded-[4px] bg-[#2b2b2b] hover:bg-[#353535] border border-[#3d3d3d] text-[#e0e0e0] text-[12px] cursor-pointer"
          >
            Check for Updates...
          </button>
          <button
            onClick={onClose}
            className="h-8 px-4 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium cursor-pointer"
          >
            OK
          </button>
        </div>
      </div>
    </div>
  );
}
