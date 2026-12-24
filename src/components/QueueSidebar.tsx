import { useMemo, useState } from "react";
import { FileImage, Search, X } from "lucide-react";
import type { BatchScanItem } from "../types/metadata";
import { formatBytes } from "../api/tauri";

interface QueueSidebarProps {
  items: BatchScanItem[];
  selectedPath: string | null;
  onSelect: (path: string) => void;
  onRemove: (path: string) => void;
}

export function QueueSidebar({
  items,
  selectedPath,
  onSelect,
  onRemove,
}: QueueSidebarProps) {
  const [filter, setFilter] = useState("");

  const visible = useMemo(() => {
    const q = filter.trim().toLowerCase();
    if (!q) return items;
    return items.filter(
      (i) =>
        i.file_name.toLowerCase().includes(q) ||
        i.detected_format.toLowerCase().includes(q)
    );
  }, [items, filter]);

  if (items.length === 0) return null;

  return (
    <aside className="w-60 border-r border-[#323232] bg-[#202020] flex flex-col shrink-0 select-none">
      <div className="px-3 py-2 border-b border-[#2b2b2b] space-y-2">
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wide text-[#969696]">
            Workspace Files
          </span>
          <span className="text-[11px] font-mono-tech text-[#969696]">
            {items.length}
          </span>
        </div>

        {items.length > 3 && (
          <div className="relative">
            <Search className="w-3.5 h-3.5 text-[#969696] absolute left-2 top-1/2 -translate-y-1/2" />
            <input
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              placeholder="Filter files..."
              className="w-full h-7 pl-7 pr-2 rounded-[4px] bg-[#272727] border border-[#363636] focus:border-[#60cdff] text-[12px] text-[#f3f3f3] placeholder:text-[#848484] outline-none"
            />
          </div>
        )}
      </div>

      <div className="flex-1 overflow-y-auto p-1.5 space-y-0.5">
        {visible.map((item) => {
          const active = item.path === selectedPath;
          const risk = item.risk_summary;
          const hasHigh =
            risk.has_gps ||
            risk.has_stealth_lsb ||
            risk.has_zone_identifier ||
            risk.has_trailing_bytes;
          const hasMed =
            risk.has_ai_metadata ||
            risk.has_c2pa ||
            risk.has_embedded_thumbnail ||
            risk.total_metadata_tags > 0;

          const statusDot = hasHigh
            ? "bg-[#d13438]"
            : hasMed
              ? "bg-[#d9a441]"
              : "bg-[#6ccb5f]";

          const flags: string[] = [];
          if (risk.has_gps) flags.push("GPS");
          if (risk.has_stealth_lsb) flags.push("LSB");
          if (risk.has_ai_metadata) flags.push("AI");
          if (risk.has_zone_identifier) flags.push("ADS");

          return (
            <div
              key={item.path}
              onClick={() => onSelect(item.path)}
              className={`group relative rounded-[4px] pl-3 pr-2 py-1.5 cursor-pointer flex items-center justify-between gap-2 transition-colors ${
                active
                  ? "bg-[#2d2d2d] text-[#f3f3f3]"
                  : "text-[#c8c8c8] hover:bg-[#282828]"
              }`}
              title={item.path}
            >
              {/* Windows 11 Settings-style left active indicator pill */}
              {active && (
                <span className="absolute left-0.5 top-2 bottom-2 w-[3px] rounded-full bg-[#60cdff]" />
              )}

              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-1.5">
                  <FileImage className="w-3.5 h-3.5 text-[#969696] shrink-0" />
                  <span className="text-[12px] font-medium truncate">
                    {item.file_name}
                  </span>
                </div>
                <div className="mt-0.5 pl-5 flex items-center gap-1.5 text-[11px] text-[#969696]">
                  <span className={`w-1.5 h-1.5 rounded-full shrink-0 ${statusDot}`} />
                  <span>{item.detected_format}</span>
                  <span>·</span>
                  <span>{formatBytes(item.byte_size)}</span>
                  <span>·</span>
                  <span>{risk.total_metadata_tags}</span>
                  {flags.length > 0 && (
                    <span className="text-[#c8c8c8] font-mono-tech text-[10px] truncate">
                      [{flags.join(",")}]
                    </span>
                  )}
                </div>
              </div>

              <button
                onClick={(e) => {
                  e.stopPropagation();
                  onRemove(item.path);
                }}
                className="opacity-0 group-hover:opacity-100 p-0.5 rounded-[3px] hover:bg-[#3a3a3a] text-[#969696] hover:text-[#f3f3f3] cursor-pointer shrink-0"
                title="Remove from list"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          );
        })}
      </div>
    </aside>
  );
}
