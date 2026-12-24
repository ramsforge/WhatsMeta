import { useMemo, useState } from "react";
import { Search, Plus, Trash2, RotateCcw, Lock } from "lucide-react";
import type { MetadataTag, TagWriteOp } from "../types/metadata";

interface AllMetadataTabProps {
  tags: MetadataTag[];
  pendingOps: Map<string, TagWriteOp>;
  onUpdateOp: (op: TagWriteOp) => void;
  onClearOp: (writableKey: string) => void;
}

const COMMON_NEW_TAGS = [
  { key: "IFD0:Artist", label: "Artist" },
  { key: "IFD0:Copyright", label: "Copyright" },
  { key: "IFD0:ImageDescription", label: "Image Description" },
  { key: "ExifIFD:UserComment", label: "User Comment" },
  { key: "XMP-dc:Creator", label: "XMP Creator" },
  { key: "XMP-dc:Rights", label: "XMP Rights" },
  { key: "PNG:Description", label: "PNG Description" },
  { key: "PNG:Author", label: "PNG Author" },
];

export function AllMetadataTab({
  tags,
  pendingOps,
  onUpdateOp,
  onClearOp,
}: AllMetadataTabProps) {
  const [query, setQuery] = useState("");
  const [groupFilter, setGroupFilter] = useState<string>("ALL");
  const [writableOnly, setWritableOnly] = useState(false);

  const [showAdd, setShowAdd] = useState(false);
  const [newKey, setNewKey] = useState("IFD0:Copyright");
  const [newValue, setNewValue] = useState("");

  const groups = useMemo(() => {
    const set = new Set<string>();
    for (const t of tags) set.add(t.group_family0);
    return ["ALL", "AI", "PRIVACY", ...Array.from(set).sort()];
  }, [tags]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return tags.filter((t) => {
      if (writableOnly && !t.writable) return false;
      if (groupFilter === "AI" && !t.is_ai_related) return false;
      if (groupFilter === "PRIVACY" && !t.is_privacy_sensitive) return false;
      if (
        groupFilter !== "ALL" &&
        groupFilter !== "AI" &&
        groupFilter !== "PRIVACY" &&
        t.group_family0 !== groupFilter
      ) {
        return false;
      }
      if (!q) return true;
      return (
        t.tag_key.toLowerCase().includes(q) ||
        t.writable_key.toLowerCase().includes(q) ||
        t.group_family0.toLowerCase().includes(q) ||
        t.group_family1.toLowerCase().includes(q) ||
        t.value.toLowerCase().includes(q)
      );
    });
  }, [tags, query, groupFilter, writableOnly]);

  const addedOps = useMemo(() => {
    const existingKeys = new Set(tags.map((t) => t.writable_key.toLowerCase()));
    return Array.from(pendingOps.values()).filter(
      (op) => !op.is_delete && !existingKeys.has(op.writable_key.toLowerCase())
    );
  }, [tags, pendingOps]);

  const handleAddTag = () => {
    const k = newKey.trim();
    if (!k) return;
    onUpdateOp({ writable_key: k, value: newValue, is_delete: false });
    setNewValue("");
    setShowAdd(false);
  };

  return (
    <div className="flex flex-col h-full bg-[#191919]">
      {/* Filter Toolbar */}
      <div className="px-3 py-2 border-b border-[#323232] bg-[#202020] space-y-2 shrink-0">
        <div className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search className="w-3.5 h-3.5 text-[#969696] absolute left-2.5 top-1/2 -translate-y-1/2" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search tag keys, groups, or values..."
              className="w-full h-7 pl-8 pr-2.5 rounded-[4px] bg-[#272727] border border-[#363636] focus:border-[#60cdff] text-[12px] text-[#f3f3f3] placeholder:text-[#848484] outline-none"
            />
          </div>

          <select
            value={groupFilter}
            onChange={(e) => setGroupFilter(e.target.value)}
            className="h-7 px-2 rounded-[4px] bg-[#272727] border border-[#363636] text-[12px] text-[#f3f3f3] outline-none"
            title="Filter by metadata group"
          >
            {groups.map((g) => (
              <option key={g} value={g}>
                Group: {g}
              </option>
            ))}
          </select>

          <label className="flex items-center gap-1.5 text-[12px] text-[#c8c8c8] px-1.5 cursor-pointer select-none">
            <input
              type="checkbox"
              checked={writableOnly}
              onChange={(e) => setWritableOnly(e.target.checked)}
              className="accent-[#0078d4]"
            />
            Writable Only
          </label>

          <button
            onClick={() => setShowAdd((s) => !s)}
            className="h-7 px-2.5 rounded-[4px] bg-[#2b2b2b] hover:bg-[#353535] border border-[#3d3d3d] text-[12px] text-[#f3f3f3] flex items-center gap-1 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
            Add Tag
          </button>
        </div>

        {showAdd && (
          <div className="p-2 rounded-[4px] bg-[#252525] border border-[#383838] flex flex-wrap items-center gap-2">
            <select
              value={COMMON_NEW_TAGS.some((c) => c.key === newKey) ? newKey : "__custom"}
              onChange={(e) => {
                if (e.target.value !== "__custom") setNewKey(e.target.value);
              }}
              className="h-7 rounded-[4px] bg-[#191919] border border-[#363636] px-2 text-[12px] text-[#f3f3f3]"
            >
              {COMMON_NEW_TAGS.map((c) => (
                <option key={c.key} value={c.key}>
                  {c.label} ({c.key})
                </option>
              ))}
              <option value="__custom">Custom Group:Tag</option>
            </select>
            <input
              value={newKey}
              onChange={(e) => setNewKey(e.target.value)}
              placeholder="Group:Tag"
              className="h-7 w-48 rounded-[4px] bg-[#191919] border border-[#363636] focus:border-[#60cdff] px-2 text-[12px] font-mono-tech text-[#f3f3f3] outline-none"
            />
            <input
              value={newValue}
              onChange={(e) => setNewValue(e.target.value)}
              placeholder="Value..."
              className="h-7 flex-1 min-w-44 rounded-[4px] bg-[#191919] border border-[#363636] focus:border-[#60cdff] px-2 text-[12px] font-mono-tech text-[#f3f3f3] outline-none"
            />
            <button
              onClick={handleAddTag}
              className="h-7 px-3 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium cursor-pointer"
            >
              Stage Add
            </button>
          </div>
        )}
      </div>

      {/* Property Grid Table */}
      <div className="flex-1 overflow-y-auto">
        {addedOps.length > 0 && (
          <div className="bg-[#232930] border-b border-[#323232] px-3 py-1.5 space-y-1">
            <div className="text-[11px] font-semibold text-[#60cdff]">
              Staged Additions ({addedOps.length})
            </div>
            {addedOps.map((op) => (
              <div
                key={op.writable_key}
                className="flex items-center justify-between gap-3 text-[12px] py-0.5"
              >
                <span className="font-mono-tech text-[#8ecbff] w-56 truncate">
                  {op.writable_key}
                </span>
                <span className="font-mono-tech text-[#f3f3f3] truncate flex-1">
                  {op.value}
                </span>
                <button
                  onClick={() => onClearOp(op.writable_key)}
                  className="text-[#969696] hover:text-[#f3f3f3] cursor-pointer"
                  title="Undo add"
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                </button>
              </div>
            ))}
          </div>
        )}

        <table className="w-full text-left border-collapse text-[12px]">
          <thead className="sticky top-0 bg-[#202020] border-b border-[#323232] text-[11px] text-[#969696] z-10 select-none">
            <tr>
              <th className="py-1.5 px-3 font-medium w-36 border-r border-[#2b2b2b]">Group</th>
              <th className="py-1.5 px-3 font-medium w-56 border-r border-[#2b2b2b]">Tag</th>
              <th className="py-1.5 px-3 font-medium">Value</th>
              <th className="py-1.5 px-3 font-medium w-16 text-right">Edit</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-[#252525]">
            {filtered.map((tag) => {
              const op = tag.writable_key ? pendingOps.get(tag.writable_key) : undefined;
              const isDeleted = op?.is_delete ?? false;
              const editedVal = op && !op.is_delete ? op.value ?? "" : tag.value;
              const isModified = Boolean(op && !op.is_delete && op.value !== tag.value);

              const riskDot =
                tag.risk_level === "critical"
                  ? "bg-[#d13438]"
                  : tag.risk_level === "high"
                    ? "bg-[#d9a441]"
                    : tag.risk_level === "medium"
                      ? "bg-[#60cdff]"
                      : "bg-[#4a4a4a]";

              return (
                <tr
                  key={tag.id}
                  className={`hover:bg-[#242424] ${
                    isDeleted
                      ? "bg-[#2e1e1f]/60 opacity-65"
                      : isModified
                        ? "bg-[#1d2833]"
                        : ""
                  }`}
                >
                  <td className="py-1.5 px-3 align-top border-r border-[#252525]">
                    <div className="flex items-center gap-1.5">
                      <span className={`w-1.5 h-1.5 rounded-full shrink-0 ${riskDot}`} />
                      <span className="font-mono-tech text-[11.5px] text-[#e0e0e0]">
                        {tag.group_family1}
                      </span>
                    </div>
                    <div className="text-[10.5px] text-[#848484] pl-3">
                      {tag.group_family0}
                    </div>
                  </td>

                  <td className="py-1.5 px-3 align-top border-r border-[#252525]">
                    <div className="font-mono-tech text-[11.5px] text-[#f3f3f3] break-all">
                      {tag.tag_key}
                    </div>
                    {tag.is_ai_related && (
                      <span className="text-[10px] text-[#8ecbff] font-medium">AI Tag</span>
                    )}
                  </td>

                  <td className="py-1 px-2 align-top">
                    {tag.writable && !isDeleted && tag.value_type !== "binary" ? (
                      <textarea
                        rows={editedVal.includes("\n") || editedVal.length > 90 ? 3 : 1}
                        value={editedVal}
                        onChange={(e) => {
                          const v = e.target.value;
                          if (v === tag.value) {
                            onClearOp(tag.writable_key);
                          } else {
                            onUpdateOp({
                              writable_key: tag.writable_key,
                              value: v,
                              is_delete: false,
                            });
                          }
                        }}
                        className="w-full bg-transparent border border-transparent hover:border-[#383838] focus:border-[#60cdff] focus:bg-[#141414] rounded-[3px] px-1.5 py-0.5 font-mono-tech text-[11.5px] text-[#e0e0e0] outline-none resize-y"
                      />
                    ) : (
                      <div
                        className={`px-1.5 py-0.5 font-mono-tech text-[11.5px] break-all whitespace-pre-wrap max-h-40 overflow-y-auto ${
                          isDeleted ? "line-through text-[#f28b82]" : "text-[#c8c8c8]"
                        }`}
                      >
                        {tag.value}
                      </div>
                    )}
                  </td>

                  <td className="py-1.5 px-3 align-top text-right">
                    {!tag.writable ? (
                      <span className="inline-flex text-[#666666]" title="Read-only field">
                        <Lock className="w-3.5 h-3.5" />
                      </span>
                    ) : op ? (
                      <button
                        onClick={() => onClearOp(tag.writable_key)}
                        className="p-1 rounded-[3px] bg-[#2e2e2e] hover:bg-[#3a3a3a] text-[#60cdff] cursor-pointer"
                        title="Revert change"
                      >
                        <RotateCcw className="w-3.5 h-3.5" />
                      </button>
                    ) : (
                      <button
                        onClick={() =>
                          onUpdateOp({
                            writable_key: tag.writable_key,
                            value: null,
                            is_delete: true,
                          })
                        }
                        className="p-1 rounded-[3px] hover:bg-[#3a2628] text-[#969696] hover:text-[#f28b82] cursor-pointer"
                        title="Mark tag for deletion"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    )}
                  </td>
                </tr>
              );
            })}
            {filtered.length === 0 && (
              <tr>
                <td colSpan={4} className="py-10 text-center text-[#848484]">
                  No tags match the active filter ({tags.length} total tags in file).
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
