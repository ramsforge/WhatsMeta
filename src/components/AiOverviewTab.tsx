import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  Info,
  Trash2,
} from "lucide-react";
import type { ImageInspectionResult, PngTextChunkEdit, TagWriteOp } from "../types/metadata";

interface AiOverviewTabProps {
  data: ImageInspectionResult;
  stripStealthLsb: boolean;
  stripNtfsAds: boolean;
  onToggleStealthLsb: (v: boolean) => void;
  onToggleNtfsAds: (v: boolean) => void;
  onStageTagEdits: (ops: TagWriteOp[]) => void;
  onStagePngEdits: (edits: PngTextChunkEdit[]) => void;
  onTriggerPreset: (preset: "strip_ai_only") => void;
}

export function AiOverviewTab({
  data,
  stripStealthLsb,
  stripNtfsAds,
  onToggleStealthLsb,
  onToggleNtfsAds,
  onStageTagEdits,
  onStagePngEdits,
  onTriggerPreset,
}: AiOverviewTabProps) {
  const { ai, risk_summary, ntfs_streams, file } = data;
  const isPng = file.detected_format === "PNG";

  const [a1111Pos, setA1111Pos] = useState(ai.a1111?.positive_prompt ?? "");
  const [a1111Neg, setA1111Neg] = useState(ai.a1111?.negative_prompt ?? "");
  const [a1111Params, setA1111Params] = useState(ai.a1111?.parameters ?? []);
  const [comfyPrompt, setComfyPrompt] = useState(ai.comfyui?.prompt_json ?? "");
  const [comfyWorkflow, setComfyWorkflow] = useState(ai.comfyui?.workflow_json ?? "");
  const [comfySubTab, setComfySubTab] = useState<"summary" | "prompt" | "workflow">("summary");
  const [jsonErr, setJsonErr] = useState<string | null>(null);
  const [copiedGps, setCopiedGps] = useState(false);

  useEffect(() => {
    setA1111Pos(ai.a1111?.positive_prompt ?? "");
    setA1111Neg(ai.a1111?.negative_prompt ?? "");
    setA1111Params(ai.a1111?.parameters ?? []);
    setComfyPrompt(ai.comfyui?.prompt_json ?? "");
    setComfyWorkflow(ai.comfyui?.workflow_json ?? "");
    setComfySubTab("summary");
    setJsonErr(null);
  }, [data]);

  const stageA1111Save = () => {
    const paramStr = a1111Params
      .filter((p) => p.key.trim().length > 0)
      .map((p) => {
        const v = p.value.trim();
        return v.includes(",") || v.includes(":")
          ? `${p.key.trim()}: "${v.replace(/^"|"$/g, "")}"`
          : `${p.key.trim()}: ${v}`;
      })
      .join(", ");

    let full = a1111Pos.trim();
    if (a1111Neg.trim()) {
      full += (full ? "\n" : "") + `Negative prompt: ${a1111Neg.trim()}`;
    }
    if (paramStr) {
      full += (full ? "\n" : "") + paramStr;
    }

    if (isPng) {
      onStagePngEdits([{ keyword: "parameters", text: full, is_delete: false }]);
    } else {
      onStageTagEdits([
        { writable_key: "ExifIFD:UserComment", value: full, is_delete: false },
      ]);
    }
  };

  const stageComfySave = () => {
    setJsonErr(null);
    const edits: PngTextChunkEdit[] = [];
    const tagOps: TagWriteOp[] = [];

    if (comfyPrompt.trim()) {
      try {
        const minified = JSON.stringify(JSON.parse(comfyPrompt));
        if (isPng) {
          edits.push({ keyword: "prompt", text: minified, is_delete: false });
        } else {
          tagOps.push({
            writable_key: "IFD0:Model",
            value: `Prompt: ${minified}`,
            is_delete: false,
          });
        }
      } catch (e) {
        setJsonErr(`Invalid ComfyUI Prompt JSON: ${String(e)}`);
        return;
      }
    }

    if (comfyWorkflow.trim()) {
      try {
        const minified = JSON.stringify(JSON.parse(comfyWorkflow));
        if (isPng) {
          edits.push({ keyword: "workflow", text: minified, is_delete: false });
        } else {
          tagOps.push({
            writable_key: "IFD0:Make",
            value: `Workflow: ${minified}`,
            is_delete: false,
          });
        }
      } catch (e) {
        setJsonErr(`Invalid ComfyUI Workflow JSON: ${String(e)}`);
        return;
      }
    }

    if (edits.length > 0) onStagePngEdits(edits);
    if (tagOps.length > 0) onStageTagEdits(tagOps);
  };

  return (
    <div className="h-full overflow-y-auto p-5 space-y-6 bg-[#191919]">
      {/* Section 1: Forensic Summary Report Table */}
      <section className="space-y-2">
        <div className="flex items-center justify-between gap-2">
          <div>
            <h2 className="text-[14px] font-semibold text-[#f3f3f3]">
              Forensic Analysis Summary
            </h2>
            <p className="text-[12px] text-[#969696]">
              Consolidated findings across container metadata, AI provenance, steganography, and NTFS streams.
            </p>
          </div>
          {ai.detected && (
            <button
              onClick={() => onTriggerPreset("strip_ai_only")}
              className="h-7 px-3 rounded-[4px] bg-[#2b2b2b] hover:bg-[#353535] border border-[#3d3d3d] text-[12px] text-[#f3f3f3] flex items-center gap-1.5 cursor-pointer"
            >
              <Trash2 className="w-3.5 h-3.5 text-[#c8c8c8]" />
              <span>Strip AI Metadata</span>
            </button>
          )}
        </div>

        <div className="border border-[#323232] rounded-[4px] bg-[#202020] overflow-hidden">
          <table className="w-full text-left border-collapse text-[12px]">
            <tbody className="divide-y divide-[#2b2b2b]">
              <SummaryRow
                label="AI Generators"
                value={ai.detected ? ai.generators.join("; ") : "None detected"}
                status={ai.detected ? "info" : "ok"}
              />
              <SummaryRow
                label="Stealth LSB Steganography"
                value={
                  ai.stealth_lsb
                    ? `Detected in ${ai.stealth_lsb.mode.toUpperCase()} channel (${ai.stealth_lsb.byte_length} bytes, ${ai.stealth_lsb.compressed ? "gzip" : "raw"})`
                    : "None detected"
                }
                status={ai.stealth_lsb ? "error" : "ok"}
              />
              <SummaryRow
                label="C2PA Content Credentials"
                value={
                  ai.c2pa
                    ? `${ai.c2pa.validation_state} — ${ai.c2pa.active_generator ?? "Signed JUMBF Manifest"}`
                    : "None detected"
                }
                status={ai.c2pa ? "info" : "ok"}
              />
              <SummaryRow
                label="IPTC Digital Source Type"
                value={ai.iptc_digital_source_type ?? "Not set"}
                status={ai.iptc_digital_source_type ? "info" : "ok"}
              />
              <SummaryRow
                label="GPS Location"
                value={risk_summary.gps_coordinates ?? "None detected"}
                status={risk_summary.has_gps ? "error" : "ok"}
                action={
                  risk_summary.gps_coordinates ? (
                    <button
                      onClick={() => {
                        navigator.clipboard.writeText(risk_summary.gps_coordinates ?? "");
                        setCopiedGps(true);
                        setTimeout(() => setCopiedGps(false), 1400);
                      }}
                      className="text-[11px] text-[#60cdff] hover:underline inline-flex items-center gap-1 cursor-pointer"
                    >
                      {copiedGps ? <Check className="w-3 h-3" /> : <Copy className="w-3 h-3" />}
                      Copy
                    </button>
                  ) : undefined
                }
              />
              <SummaryRow
                label="Trailing EOF Data"
                value={
                  data.containers.trailing_bytes
                    ? `${data.containers.trailing_bytes.length} bytes at offset 0x${data.containers.trailing_bytes.offset.toString(16).toUpperCase()}`
                    : "None"
                }
                status={data.containers.trailing_bytes ? "error" : "ok"}
              />
              <SummaryRow
                label="NTFS Alternate Streams"
                value={
                  ntfs_streams.length > 0
                    ? ntfs_streams
                        .map(
                          (s) =>
                            `${s.stream_name} (${s.byte_size} B${s.host_url ? ` — ${s.host_url}` : ""})`
                        )
                        .join("; ")
                    : "None attached"
                }
                status={ntfs_streams.length > 0 ? "error" : "ok"}
                action={
                  ntfs_streams.length > 0 ? (
                    <label className="inline-flex items-center gap-1.5 text-[11px] text-[#e0e0e0] cursor-pointer">
                      <input
                        type="checkbox"
                        checked={stripNtfsAds}
                        onChange={(e) => onToggleNtfsAds(e.target.checked)}
                        className="accent-[#0078d4]"
                      />
                      Remove ADS on Save
                    </label>
                  ) : undefined
                }
              />
            </tbody>
          </table>
        </div>

        {ai.pixel_watermark_advisory && (
          <div className="p-2.5 rounded-[4px] bg-[#242424] border border-[#343434] text-[12px] text-[#c8c8c8] flex items-start gap-2">
            <Info className="w-4 h-4 text-[#60cdff] shrink-0 mt-0.5" />
            <span>{ai.pixel_watermark_advisory}</span>
          </div>
        )}
      </section>

      {/* Section 2: Stealth LSB Payload Report */}
      {ai.stealth_lsb && (
        <section className="space-y-2">
          <div className="flex items-center justify-between">
            <h3 className="text-[13px] font-semibold text-[#f3f3f3]">
              Stealth LSB Payload ({ai.stealth_lsb.mode.toUpperCase()} Channel)
            </h3>
            <label className="flex items-center gap-2 text-[12px] text-[#e0e0e0] cursor-pointer">
              <input
                type="checkbox"
                checked={stripStealthLsb}
                onChange={(e) => onToggleStealthLsb(e.target.checked)}
                className="accent-[#0078d4]"
              />
              Wipe Stealth LSB bits on Save
            </label>
          </div>
          <div className="p-2.5 rounded-[4px] bg-[#2e1e1f] border border-[#523033] text-[12px] text-[#f2b8b5] flex items-center gap-2">
            <AlertTriangle className="w-4 h-4 text-[#f28b82] shrink-0" />
            <span>
              Hidden {ai.stealth_lsb.compressed ? "gzip-compressed" : "uncompressed"} metadata ({ai.stealth_lsb.byte_length} bytes / {ai.stealth_lsb.bit_length} bits) embedded in pixel LSBs. Standard tag strippers do not remove this unless Stealth LSB wiping or Pixel Re-encode is enabled.
            </span>
          </div>
          <pre className="p-3 rounded-[4px] bg-[#141414] border border-[#323232] text-[11.5px] font-mono-tech text-[#d4d4d4] max-h-56 overflow-auto whitespace-pre-wrap">
            {ai.stealth_lsb.parsed_json
              ? JSON.stringify(ai.stealth_lsb.parsed_json, null, 2)
              : ai.stealth_lsb.decoded_text}
          </pre>
        </section>
      )}

      {/* Section 3: Automatic1111 / Forge Editor */}
      {ai.a1111 && (
        <section className="space-y-2">
          <div className="flex items-center justify-between gap-2">
            <div>
              <h3 className="text-[13px] font-semibold text-[#f3f3f3]">
                Automatic1111 / Forge Parameters
              </h3>
              <p className="text-[11px] text-[#969696]">
                Source: {ai.a1111.source_location}
              </p>
            </div>
            <div className="flex items-center gap-1.5">
              <button
                onClick={stageA1111Save}
                className="h-7 px-3 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium cursor-pointer"
              >
                Stage A1111 Edits
              </button>
              <button
                onClick={() =>
                  isPng
                    ? onStagePngEdits([{ keyword: "parameters", text: null, is_delete: true }])
                    : onStageTagEdits([{ writable_key: "ExifIFD:UserComment", value: null, is_delete: true }])
                }
                className="h-7 px-2.5 rounded-[4px] bg-[#272727] hover:bg-[#343434] border border-[#3a3a3a] text-[12px] text-[#f28b82] cursor-pointer"
              >
                Remove
              </button>
            </div>
          </div>

          <div className="border border-[#323232] rounded-[4px] bg-[#202020] divide-y divide-[#2b2b2b]">
            <div className="p-3 space-y-1">
              <label className="block text-[11px] font-medium text-[#969696]">
                Positive Prompt
              </label>
              <textarea
                rows={3}
                value={a1111Pos}
                onChange={(e) => setA1111Pos(e.target.value)}
                className="w-full rounded-[4px] bg-[#191919] border border-[#363636] focus:border-[#60cdff] px-2.5 py-1.5 text-[12px] font-mono-tech text-[#f3f3f3] outline-none"
              />
            </div>

            <div className="p-3 space-y-1">
              <label className="block text-[11px] font-medium text-[#969696]">
                Negative Prompt
              </label>
              <textarea
                rows={2}
                value={a1111Neg}
                onChange={(e) => setA1111Neg(e.target.value)}
                className="w-full rounded-[4px] bg-[#191919] border border-[#363636] focus:border-[#60cdff] px-2.5 py-1.5 text-[12px] font-mono-tech text-[#f3f3f3] outline-none"
              />
            </div>

            <div className="overflow-x-auto">
              <table className="w-full text-left border-collapse text-[12px]">
                <thead className="bg-[#252525] border-b border-[#323232] text-[11px] text-[#969696]">
                  <tr>
                    <th className="py-1.5 px-3 font-medium w-48">Parameter</th>
                    <th className="py-1.5 px-3 font-medium">Value</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-[#2a2a2a]">
                  {a1111Params.map((kv, idx) => (
                    <tr key={`${kv.key}-${idx}`} className="hover:bg-[#262626]">
                      <td className="py-1.5 px-3 text-[#c8c8c8] font-medium">{kv.key}</td>
                      <td className="py-1 px-2">
                        <input
                          value={kv.value}
                          onChange={(e) => {
                            const next = [...a1111Params];
                            next[idx] = { ...kv, value: e.target.value };
                            setA1111Params(next);
                          }}
                          className="w-full bg-transparent border border-transparent focus:border-[#60cdff] focus:bg-[#191919] rounded-[3px] px-1.5 py-0.5 font-mono-tech text-[12px] text-[#f3f3f3] outline-none"
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </section>
      )}

      {/* Section 4: ComfyUI Workflow & Prompt Graph */}
      {ai.comfyui && (
        <section className="space-y-2">
          <div className="flex items-center justify-between gap-2 flex-wrap">
            <div>
              <h3 className="text-[13px] font-semibold text-[#f3f3f3]">
                ComfyUI Graph Metadata
              </h3>
              <p className="text-[11px] text-[#969696]">
                Source: {ai.comfyui.source_location}
              </p>
            </div>
            <div className="flex items-center gap-1.5">
              <button
                onClick={stageComfySave}
                className="h-7 px-3 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium cursor-pointer"
              >
                Stage JSON Edits
              </button>
              <button
                onClick={() =>
                  isPng
                    ? onStagePngEdits([
                        { keyword: "prompt", text: null, is_delete: true },
                        { keyword: "workflow", text: null, is_delete: true },
                      ])
                    : onStageTagEdits([
                        { writable_key: "IFD0:Model", value: null, is_delete: true },
                        { writable_key: "IFD0:Make", value: null, is_delete: true },
                      ])
                }
                className="h-7 px-2.5 rounded-[4px] bg-[#272727] hover:bg-[#343434] border border-[#3a3a3a] text-[12px] text-[#f28b82] cursor-pointer"
              >
                Remove Graphs
              </button>
            </div>
          </div>

          {jsonErr && (
            <div className="p-2 rounded-[4px] bg-[#2e1e1f] border border-[#523033] text-[12px] text-[#f28b82]">
              {jsonErr}
            </div>
          )}

          <div className="border border-[#323232] rounded-[4px] bg-[#202020] overflow-hidden">
            <div className="bg-[#252525] border-b border-[#323232] px-2 flex items-center gap-1">
              <SubTab active={comfySubTab === "summary"} onClick={() => setComfySubTab("summary")} label="Extracted Summary" />
              {ai.comfyui.prompt_json !== null && (
                <SubTab active={comfySubTab === "prompt"} onClick={() => setComfySubTab("prompt")} label="Prompt JSON (Editable)" />
              )}
              {ai.comfyui.workflow_json !== null && (
                <SubTab active={comfySubTab === "workflow"} onClick={() => setComfySubTab("workflow")} label="Workflow JSON (Editable)" />
              )}
            </div>

            {comfySubTab === "summary" && (
              <table className="w-full text-left border-collapse text-[12px]">
                <tbody className="divide-y divide-[#2b2b2b]">
                  <SummaryRow
                    label="Models / Checkpoints"
                    value={
                      ai.comfyui.extracted_models.length > 0
                        ? ai.comfyui.extracted_models.join(", ")
                        : "None detected"
                    }
                    mono
                  />
                  <SummaryRow
                    label="LoRAs"
                    value={
                      ai.comfyui.extracted_loras.length > 0
                        ? ai.comfyui.extracted_loras.join(", ")
                        : "None detected"
                    }
                    mono
                  />
                  <SummaryRow
                    label="Sampler Nodes"
                    value={
                      ai.comfyui.extracted_samplers.length > 0
                        ? ai.comfyui.extracted_samplers
                            .map(
                              (s) =>
                                `#${s.node_id}: ${s.sampler ?? "?"}/${s.scheduler ?? "?"} (steps ${s.steps ?? "?"}, cfg ${s.cfg ?? "?"}, seed ${s.seed ?? "?"})`
                            )
                            .join(" | ")
                        : "None detected"
                    }
                    mono
                  />
                  <SummaryRow
                    label="Positive Prompts"
                    value={
                      ai.comfyui.extracted_positive_prompts.length > 0
                        ? ai.comfyui.extracted_positive_prompts.join("\n")
                        : "None"
                    }
                    mono
                  />
                  {ai.comfyui.extracted_negative_prompts.length > 0 && (
                    <SummaryRow
                      label="Negative Prompts"
                      value={ai.comfyui.extracted_negative_prompts.join("\n")}
                      mono
                    />
                  )}
                </tbody>
              </table>
            )}

            {comfySubTab === "prompt" && (
              <div className="p-3">
                <textarea
                  rows={12}
                  value={comfyPrompt}
                  onChange={(e) => setComfyPrompt(e.target.value)}
                  className="w-full rounded-[4px] bg-[#141414] border border-[#363636] focus:border-[#60cdff] p-2.5 text-[11.5px] font-mono-tech text-[#e0e0e0] outline-none"
                />
              </div>
            )}

            {comfySubTab === "workflow" && (
              <div className="p-3">
                <textarea
                  rows={12}
                  value={comfyWorkflow}
                  onChange={(e) => setComfyWorkflow(e.target.value)}
                  className="w-full rounded-[4px] bg-[#141414] border border-[#363636] focus:border-[#60cdff] p-2.5 text-[11.5px] font-mono-tech text-[#e0e0e0] outline-none"
                />
              </div>
            )}
          </div>
        </section>
      )}

      {/* Section 5: NovelAI / InvokeAI / Midjourney */}
      {ai.novelai && (
        <section className="space-y-2">
          <h3 className="text-[13px] font-semibold text-[#f3f3f3]">NovelAI Metadata</h3>
          <div className="border border-[#323232] rounded-[4px] bg-[#202020] overflow-hidden">
            <table className="w-full text-left border-collapse text-[12px]">
              <tbody className="divide-y divide-[#2b2b2b]">
                <SummaryRow label="Software" value={ai.novelai.software ?? "—"} />
                <SummaryRow label="Title" value={ai.novelai.title ?? "—"} />
                <SummaryRow label="Description" value={ai.novelai.description ?? "—"} mono />
                {ai.novelai.raw_fields.map((f) => (
                  <SummaryRow key={f.key} label={f.key} value={f.value} mono />
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}

      {ai.invokeai && (
        <section className="space-y-2">
          <h3 className="text-[13px] font-semibold text-[#f3f3f3]">
            InvokeAI Metadata ({ai.invokeai.format_kind})
          </h3>
          <pre className="p-3 rounded-[4px] bg-[#141414] border border-[#323232] text-[11.5px] font-mono-tech text-[#e0e0e0] max-h-60 overflow-auto">
            {ai.invokeai.raw_json}
          </pre>
        </section>
      )}

      {ai.midjourney && (
        <section className="space-y-2">
          <h3 className="text-[13px] font-semibold text-[#f3f3f3]">Midjourney Metadata</h3>
          <div className="border border-[#323232] rounded-[4px] bg-[#202020] overflow-hidden">
            <table className="w-full text-left border-collapse text-[12px]">
              <tbody className="divide-y divide-[#2b2b2b]">
                <SummaryRow label="Job ID" value={ai.midjourney.job_id ?? "—"} mono />
                <SummaryRow label="Author" value={ai.midjourney.author ?? "—"} />
                <SummaryRow label="Flags" value={ai.midjourney.flags.join(" ") || "—"} mono />
                <SummaryRow label="Prompt" value={ai.midjourney.prompt} mono />
              </tbody>
            </table>
          </div>
        </section>
      )}

      {/* Section 6: C2PA Content Credentials */}
      {ai.c2pa && (
        <section className="space-y-2">
          <h3 className="text-[13px] font-semibold text-[#f3f3f3]">
            C2PA Content Credentials (JUMBF)
          </h3>
          <div className="border border-[#323232] rounded-[4px] bg-[#202020] overflow-hidden">
            <table className="w-full text-left border-collapse text-[12px]">
              <tbody className="divide-y divide-[#2b2b2b]">
                <SummaryRow label="Validation State" value={ai.c2pa.validation_state} />
                <SummaryRow
                  label="Claim Generator"
                  value={ai.c2pa.active_generator ?? (ai.c2pa.claim_generator_info.join(", ") || "Unknown")}
                />
                <SummaryRow
                  label="Cryptographic Signer"
                  value={`${ai.c2pa.signer_issuer ?? "—"}${ai.c2pa.signer_subject ? ` (${ai.c2pa.signer_subject})` : ""}`}
                />
                {ai.c2pa.actions.length > 0 && (
                  <SummaryRow
                    label="Recorded Actions"
                    value={ai.c2pa.actions
                      .map(
                        (a) =>
                          `${a.action}${a.software_agent ? ` (${a.software_agent})` : ""}${a.digital_source_type ? ` [${a.digital_source_type}]` : ""}`
                      )
                      .join("\n")}
                    mono
                  />
                )}
              </tbody>
            </table>
          </div>
          <details className="text-[12px]">
            <summary className="cursor-pointer text-[#60cdff] hover:underline">
              View Raw C2PA Manifest Store JSON
            </summary>
            <pre className="mt-2 p-3 rounded-[4px] bg-[#141414] border border-[#323232] text-[11.5px] font-mono-tech max-h-60 overflow-auto">
              {ai.c2pa.raw_manifest_json}
            </pre>
          </details>
        </section>
      )}
    </div>
  );
}

function SubTab({
  active,
  onClick,
  label,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
}) {
  return (
    <button
      onClick={onClick}
      className={`px-3 py-1.5 text-[12px] border-b-2 cursor-pointer transition-colors ${
        active
          ? "border-[#60cdff] text-[#f3f3f3] font-medium"
          : "border-transparent text-[#969696] hover:text-[#f3f3f3]"
      }`}
    >
      {label}
    </button>
  );
}

function SummaryRow({
  label,
  value,
  status,
  mono = false,
  action,
}: {
  label: string;
  value: string;
  status?: "ok" | "info" | "error";
  mono?: boolean;
  action?: React.ReactNode;
}) {
  const dotCls =
    status === "error"
      ? "bg-[#d13438]"
      : status === "info"
        ? "bg-[#60cdff]"
        : status === "ok"
          ? "bg-[#6ccb5f]"
          : "";

  return (
    <tr className="hover:bg-[#262626]">
      <td className="py-2 px-3 w-52 text-[#969696] align-top font-medium">
        <div className="flex items-center gap-2">
          {dotCls && <span className={`w-1.5 h-1.5 rounded-full shrink-0 ${dotCls}`} />}
          <span>{label}</span>
        </div>
      </td>
      <td
        className={`py-2 px-3 text-[#f3f3f3] align-top whitespace-pre-wrap break-all ${
          mono ? "font-mono-tech text-[11.5px]" : ""
        }`}
      >
        {value}
      </td>
      {action !== undefined ? (
        <td className="py-2 px-3 align-top text-right whitespace-nowrap w-32">{action}</td>
      ) : (
        <td className="w-0" />
      )}
    </tr>
  );
}
