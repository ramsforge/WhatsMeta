import type { RiskSummary } from "../types/metadata";

interface RiskPillsProps {
  risk: RiskSummary;
  compact?: boolean;
}

export function RiskPills({ risk, compact = false }: RiskPillsProps) {
  const tags: { label: string; severity: "error" | "warning" | "info" | "ok" }[] = [];

  if (risk.has_gps) tags.push({ label: "GPS", severity: "error" });
  if (risk.has_stealth_lsb) tags.push({ label: "Stealth LSB", severity: "error" });
  if (risk.has_zone_identifier) tags.push({ label: "Zone.Identifier", severity: "error" });
  if (risk.has_trailing_bytes) tags.push({ label: "EOF Tail", severity: "error" });
  if (risk.has_embedded_thumbnail) tags.push({ label: "IFD1 Thumb", severity: "warning" });
  if (risk.has_device_serial) tags.push({ label: "Serial/ID", severity: "warning" });
  if (risk.has_ai_metadata) tags.push({ label: "AI Metadata", severity: "info" });
  if (risk.has_c2pa) tags.push({ label: "C2PA", severity: "info" });
  if (!compact && risk.has_icc_profile) tags.push({ label: "ICC Profile", severity: "ok" });

  if (tags.length === 0) {
    return (
      <span className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-[4px] text-[11px] bg-[#242424] text-[#6ccb5f] border border-[#323232]">
        <span className="w-1.5 h-1.5 rounded-full bg-[#6ccb5f]" />
        Clean ({risk.total_metadata_tags} tags)
      </span>
    );
  }

  const cls = {
    error: "bg-[#2e1e1f] text-[#f28b82] border-[#523033]",
    warning: "bg-[#2e281b] text-[#f0c770] border-[#504328]",
    info: "bg-[#1c2936] text-[#8ecbff] border-[#2e4861]",
    ok: "bg-[#242424] text-[#9ed998] border-[#344234]",
  };

  return (
    <div className="flex flex-wrap gap-1">
      {tags.map((t) => (
        <span
          key={t.label}
          className={`inline-flex items-center px-1.5 py-0.5 rounded-[3px] text-[11px] font-medium border ${cls[t.severity]}`}
        >
          {t.label}
        </span>
      ))}
    </div>
  );
}
