import { useState } from "react";
import { AlertTriangle, Trash2, RotateCcw } from "lucide-react";
import type { ChunkRemovalTarget, ContainerChunk, ImageInspectionResult } from "../types/metadata";
import { formatBytes } from "../api/tauri";

interface ContainerHexTabProps {
  data: ImageInspectionResult;
  chunkRemovals: ChunkRemovalTarget[];
  stripTrailing: boolean;
  onToggleChunkRemoval: (chunk: ContainerChunk) => void;
  onToggleTrailing: (v: boolean) => void;
}

export function ContainerHexTab({
  data,
  chunkRemovals,
  stripTrailing,
  onToggleChunkRemoval,
  onToggleTrailing,
}: ContainerHexTabProps) {
  const { containers } = data;
  const [selected, setSelected] = useState<ContainerChunk | null>(
    containers.chunks[0] ?? null
  );

  const isMarked = (ch: ContainerChunk) =>
    chunkRemovals.some((t) => t.index === ch.index && t.offset === ch.offset);

  return (
    <div className="flex flex-col h-full overflow-hidden bg-[#191919]">
      {(containers.anomalies.length > 0 || containers.trailing_bytes) && (
        <div className="p-3 border-b border-[#323232] bg-[#291d1e] space-y-2 shrink-0">
          {containers.anomalies.map((a, i) => (
            <div key={i} className="flex items-center gap-2 text-[12px] text-[#f2b8b5]">
              <AlertTriangle className="w-4 h-4 text-[#f28b82] shrink-0" />
              <span>{a}</span>
            </div>
          ))}
          {containers.trailing_bytes && (
            <div className="rounded-[4px] bg-[#191919] border border-[#523033] p-2.5 text-[12px] space-y-1">
              <div className="flex items-center justify-between">
                <span className="font-semibold text-[#f28b82]">
                  Trailing EOF Payload: {containers.trailing_bytes.length} bytes @ 0x
                  {containers.trailing_bytes.offset.toString(16).toUpperCase()}
                </span>
                <label className="flex items-center gap-1.5 text-[#f3f3f3] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={stripTrailing}
                    onChange={(e) => onToggleTrailing(e.target.checked)}
                    className="accent-[#0078d4]"
                  />
                  Truncate on Save
                </label>
              </div>
              <div className="font-mono-tech text-[11px] text-[#c8c8c8] break-all">
                HEX: {containers.trailing_bytes.preview_hex}
              </div>
              <div className="font-mono-tech text-[11px] text-[#969696] break-all">
                ASCII: {containers.trailing_bytes.preview_ascii}
              </div>
            </div>
          )}
        </div>
      )}

      <div className="flex-1 flex min-h-0">
        {/* Chunk / Segment Table */}
        <div className="flex-1 overflow-y-auto border-r border-[#323232]">
          <table className="w-full text-left border-collapse text-[12px]">
            <thead className="sticky top-0 bg-[#202020] border-b border-[#323232] text-[11px] text-[#969696] select-none">
              <tr>
                <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b]">Segment / Chunk</th>
                <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b]">Category</th>
                <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b]">Offset</th>
                <th className="py-1.5 px-3 font-medium border-r border-[#2b2b2b]">Length</th>
                <th className="py-1.5 px-3 font-medium text-right">Action</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[#252525]">
              {containers.chunks.map((ch) => {
                const marked = isMarked(ch);
                const active = selected?.index === ch.index && selected?.offset === ch.offset;
                return (
                  <tr
                    key={`${ch.index}-${ch.offset}`}
                    onClick={() => setSelected(ch)}
                    className={`cursor-pointer ${
                      marked
                        ? "bg-[#2e1e1f]/60 opacity-65"
                        : active
                          ? "bg-[#2d2d2d]"
                          : "hover:bg-[#242424]"
                    }`}
                  >
                    <td className="py-1.5 px-3 border-r border-[#252525]">
                      <div className="font-mono-tech font-semibold text-[#f3f3f3]">
                        {ch.id}
                      </div>
                      <div className="text-[11px] text-[#969696] truncate max-w-xs">
                        {ch.summary}
                      </div>
                    </td>
                    <td className="py-1.5 px-3 border-r border-[#252525] font-mono-tech text-[11px] text-[#c8c8c8]">
                      {ch.category}
                    </td>
                    <td className="py-1.5 px-3 border-r border-[#252525] font-mono-tech text-[11px] text-[#969696]">
                      0x{ch.offset.toString(16).toUpperCase()}
                    </td>
                    <td className="py-1.5 px-3 border-r border-[#252525] font-mono-tech text-[11px] text-[#c8c8c8]">
                      {formatBytes(ch.length)}
                    </td>
                    <td className="py-1.5 px-3 text-right">
                      {ch.removable && containers.supports_native_surgical_strip ? (
                        <button
                          onClick={(e) => {
                            e.stopPropagation();
                            onToggleChunkRemoval(ch);
                          }}
                          className={`p-1 rounded-[3px] cursor-pointer ${
                            marked
                              ? "bg-[#2e2e2e] text-[#60cdff]"
                              : "hover:bg-[#3a2628] text-[#969696] hover:text-[#f28b82]"
                          }`}
                          title={marked ? "Undo remove chunk" : "Mark chunk for removal"}
                        >
                          {marked ? (
                            <RotateCcw className="w-3.5 h-3.5" />
                          ) : (
                            <Trash2 className="w-3.5 h-3.5" />
                          )}
                        </button>
                      ) : (
                        <span className="text-[11px] text-[#666666]">
                          {ch.removable ? "ExifTool" : "Core"}
                        </span>
                      )}
                    </td>
                  </tr>
                );
              })}
              {containers.chunks.length === 0 && (
                <tr>
                  <td colSpan={5} className="py-8 text-center text-[#848484]">
                    No binary chunk table parsed for {containers.format}; see All Metadata for decoded tags.
                  </td>
                </tr>
              )}
            </tbody>
          </table>
        </div>

        {/* Right Payload / Hex Inspector */}
        <div className="w-84 bg-[#202020] p-3.5 overflow-y-auto shrink-0 space-y-3">
          <div className="text-[11px] font-semibold uppercase tracking-wide text-[#969696]">
            Binary Payload Inspector
          </div>
          {selected ? (
            <>
              <div className="rounded-[4px] bg-[#272727] border border-[#323232] p-2.5 text-[12px] space-y-1">
                <div className="font-mono-tech text-[#f3f3f3] font-semibold">
                  {selected.id}
                </div>
                <div className="text-[#c8c8c8]">{selected.summary}</div>
                <div className="text-[11px] font-mono-tech text-[#969696]">
                  Offset: 0x{selected.offset.toString(16).toUpperCase()} · Length: {selected.length} B
                </div>
              </div>

              {selected.raw_preview_hex && (
                <div>
                  <div className="text-[11px] text-[#969696] mb-1">Hex Preview</div>
                  <div className="p-2.5 rounded-[4px] bg-[#141414] border border-[#323232] font-mono-tech text-[11px] text-[#d4d4d4] break-all">
                    {selected.raw_preview_hex}
                  </div>
                </div>
              )}

              {selected.text_preview && (
                <div>
                  <div className="text-[11px] text-[#969696] mb-1">Decoded Text</div>
                  <pre className="p-2.5 rounded-[4px] bg-[#141414] border border-[#323232] font-mono-tech text-[11px] text-[#e0e0e0] whitespace-pre-wrap break-all max-h-72 overflow-y-auto">
                    {selected.text_preview}
                  </pre>
                </div>
              )}
            </>
          ) : (
            <div className="text-[12px] text-[#848484]">
              Select a segment to inspect its offset, hex bytes, and decoded text.
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
