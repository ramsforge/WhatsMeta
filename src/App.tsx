import { useCallback, useEffect, useMemo, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FilePlus, FolderOpen } from "lucide-react";
import type {
  ApplyResult,
  BatchScanItem,
  ChunkRemovalTarget,
  ContainerChunk,
  DiffPreview,
  EditPlan,
  EngineHealth,
  ImageInspectionResult,
  OutputOptions,
  PngTextChunkEdit,
  StripPreset,
  TagWriteOp,
  UpdateStatusSnapshot,
} from "./types/metadata";
import {
  api,
  buildPresetPlan,
  createDefaultOutputOptions,
  onBatchProgress,
  onUpdaterState,
  pickFolder,
  pickImageFiles,
  subscribeDragDrop,
} from "./api/tauri";
import { TopBar } from "./components/TopBar";
import { QueueSidebar } from "./components/QueueSidebar";
import { ImagePreviewPane } from "./components/ImagePreviewPane";
import { AiOverviewTab } from "./components/AiOverviewTab";
import { AllMetadataTab } from "./components/AllMetadataTab";
import { ContainerHexTab } from "./components/ContainerHexTab";
import { DiffSaveModal } from "./components/DiffSaveModal";
import { BatchStudio } from "./components/BatchStudio";
import { StatusBar } from "./components/StatusBar";
import { BrandMark } from "./components/BrandMark";
import { AboutModal } from "./components/AboutModal";
import { UpdaterModal } from "./components/UpdaterModal";
import { WindowTitleBar } from "./components/WindowTitleBar";

type ResizeDir =
  | "East"
  | "North"
  | "NorthEast"
  | "NorthWest"
  | "South"
  | "SouthEast"
  | "SouthWest"
  | "West";

type InspectorTab = "overview" | "all" | "containers";

export default function App() {
  const [health, setHealth] = useState<EngineHealth | null>(null);
  const [splashReady, setSplashReady] = useState(false);
  const [aboutOpen, setAboutOpen] = useState(false);
  const [updaterOpen, setUpdaterOpen] = useState(false);
  const [updaterSnap, setUpdaterSnap] = useState<UpdateStatusSnapshot | null>(null);
  const [isMaximized, setIsMaximized] = useState(false);
  const [queue, setQueue] = useState<BatchScanItem[]>([]);
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [inspection, setInspection] = useState<ImageInspectionResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [isDragging, setIsDragging] = useState(false);
  const [viewMode, setViewMode] = useState<"single" | "batch">("single");
  const [activeTab, setActiveTab] = useState<InspectorTab>("overview");
  const [detailsOpen, setDetailsOpen] = useState(true);
  const [refreshTick, setRefreshTick] = useState(1);

  // Staged edits for active file
  const [pendingTagOps, setPendingTagOps] = useState<Map<string, TagWriteOp>>(new Map());
  const [pendingPngEdits, setPendingPngEdits] = useState<PngTextChunkEdit[]>([]);
  const [chunkRemovals, setChunkRemovals] = useState<ChunkRemovalTarget[]>([]);
  const [stripTrailing, setStripTrailing] = useState(false);
  const [stripStealthLsb, setStripStealthLsb] = useState(false);
  const [stripNtfsAds, setStripNtfsAds] = useState(false);

  const [outputOptions, setOutputOptions] = useState<OutputOptions>(
    createDefaultOutputOptions
  );
  const [modalPlan, setModalPlan] = useState<EditPlan | null>(null);
  const [modalDiff, setModalDiff] = useState<DiffPreview | null>(null);

  const resetStagedEdits = useCallback(() => {
    setPendingTagOps(new Map());
    setPendingPngEdits([]);
    setChunkRemovals([]);
    setStripTrailing(false);
    setStripStealthLsb(false);
    setStripNtfsAds(false);
  }, []);

  const loadInspection = useCallback(
    async (path: string) => {
      setLoading(true);
      setErrorBanner(null);
      resetStagedEdits();
      try {
        const res = await api.inspectImage(path);
        setInspection(res);
        setSelectedPath(path);
      } catch (err) {
        setErrorBanner(String(err));
      } finally {
        setLoading(false);
      }
    },
    [resetStagedEdits]
  );

  const ingestPaths = useCallback(
    async (rawPaths: string[]) => {
      if (rawPaths.length === 0) return;
      setLoading(true);
      setErrorBanner(null);
      try {
        const expanded = await api.expandPaths(rawPaths, true);
        if (expanded.length === 0) {
          setErrorBanner("No supported image files found in selection.");
          setLoading(false);
          return;
        }
        const scanned = await api.inspectBatchScan(expanded);
        setQueue((prev) => {
          const map = new Map(prev.map((i) => [i.path, i]));
          for (const item of scanned) map.set(item.path, item);
          return Array.from(map.values());
        });

        if (expanded.length > 1 && queue.length === 0) {
          setViewMode("batch");
        } else {
          setViewMode("single");
        }
        await loadInspection(expanded[0]);
      } catch (err) {
        setErrorBanner(String(err));
      } finally {
        setLoading(false);
      }
    },
    [loadInspection, queue.length]
  );

  const handleOpenFiles = useCallback(async () => {
    const files = await pickImageFiles();
    if (files.length > 0) await ingestPaths(files);
  }, [ingestPaths]);

  const handleOpenFolder = useCallback(async () => {
    const folder = await pickFolder();
    if (folder) await ingestPaths([folder]);
  }, [ingestPaths]);

  useEffect(() => {
    const timer = setTimeout(() => setSplashReady(true), 320);
    api
      .checkEngineHealth()
      .then((h) => setHealth(h))
      .catch(() => {})
      .finally(() => setSplashReady(true));
    api.updaterGetStatus().then(setUpdaterSnap).catch(() => {});

    let unlistenDrag: (() => void) | undefined;
    let unlistenBatch: (() => void) | undefined;
    let unlistenResize: (() => void) | undefined;
    let unlistenUpdater: (() => void) | undefined;

    onUpdaterState((snap) => setUpdaterSnap(snap))
      .then((fn) => {
        unlistenUpdater = fn;
      })
      .catch(() => {});

    try {
      const win = getCurrentWindow();
      void win.isMaximized().then(setIsMaximized).catch(() => {});
      void win
        .onResized(() => {
          void win.isMaximized().then(setIsMaximized).catch(() => {});
        })
        .then((fn) => {
          unlistenResize = fn;
        })
        .catch(() => {});
    } catch {
      // Ignore outside Tauri runtime
    }

    subscribeDragDrop(
      () => setIsDragging(true),
      () => setIsDragging(false),
      (paths) => {
        void ingestPaths(paths);
      }
    ).then((fn) => {
      unlistenDrag = fn;
    });

    onBatchProgress(() => {}).then((fn) => {
      unlistenBatch = fn;
    });

    return () => {
      clearTimeout(timer);
      unlistenDrag?.();
      unlistenBatch?.();
      unlistenResize?.();
      unlistenUpdater?.();
    };
  }, [ingestPaths]);

  const pendingEditCount = useMemo(() => {
    return (
      pendingTagOps.size +
      pendingPngEdits.length +
      chunkRemovals.length +
      (stripTrailing ? 1 : 0) +
      (stripStealthLsb ? 1 : 0) +
      (stripNtfsAds ? 1 : 0)
    );
  }, [
    pendingTagOps.size,
    pendingPngEdits.length,
    chunkRemovals.length,
    stripTrailing,
    stripStealthLsb,
    stripNtfsAds,
  ]);

  const openDiffModal = useCallback(
    async (plan: EditPlan) => {
      if (!selectedPath) return;
      try {
        const diff = await api.previewDiff(selectedPath, plan);
        setModalPlan(plan);
        setModalDiff(diff);
      } catch (err) {
        setErrorBanner(String(err));
      }
    },
    [selectedPath]
  );

  const handleTriggerPreset = useCallback(
    (preset: StripPreset) => {
      const plan = buildPresetPlan(preset);
      void openDiffModal(plan);
    },
    [openDiffModal]
  );

  const handleReviewCustomEdits = useCallback(() => {
    const plan: EditPlan = {
      mode: "custom_edits",
      tag_updates: Array.from(pendingTagOps.values()),
      chunk_removals: chunkRemovals,
      png_text_edits: pendingPngEdits,
      keep_icc: true,
      strip_thumbnail: false,
      strip_trailing_bytes: stripTrailing,
      strip_stealth_lsb: stripStealthLsb,
      strip_ntfs_ads: stripNtfsAds,
      nuclear_target_format: null,
      nuclear_jpeg_quality: null,
    };
    void openDiffModal(plan);
  }, [
    pendingTagOps,
    chunkRemovals,
    pendingPngEdits,
    stripTrailing,
    stripStealthLsb,
    stripNtfsAds,
    openDiffModal,
  ]);

  // Native desktop keyboard shortcuts (Ctrl+O, Ctrl+Shift+O, Ctrl+S)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void handleOpenFolder();
      } else if (e.ctrlKey && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void handleOpenFiles();
      } else if (e.ctrlKey && e.key.toLowerCase() === "s" && selectedPath) {
        e.preventDefault();
        if (pendingEditCount > 0) {
          handleReviewCustomEdits();
        } else {
          handleTriggerPreset("strip_all_keep_icc");
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    handleOpenFiles,
    handleOpenFolder,
    handleReviewCustomEdits,
    handleTriggerPreset,
    pendingEditCount,
    selectedPath,
  ]);

  const handleConfirmApply = async (): Promise<ApplyResult> => {
    if (!selectedPath || !modalPlan) {
      throw new Error("No active plan");
    }
    const res = await api.applyChanges(selectedPath, modalPlan, outputOptions);
    if (res.success && res.output_path) {
      setRefreshTick((t) => t + 1);
      const scanned = await api.inspectBatchScan([res.output_path]);
      setQueue((prev) => {
        const map = new Map(prev.map((i) => [i.path, i]));
        for (const item of scanned) map.set(item.path, item);
        return Array.from(map.values());
      });
      await loadInspection(res.output_path);
    }
    return res;
  };

  const handleToggleChunkRemoval = (chunk: ContainerChunk) => {
    setChunkRemovals((prev) => {
      const exists = prev.some(
        (c) => c.index === chunk.index && c.offset === chunk.offset
      );
      if (exists) {
        return prev.filter(
          (c) => !(c.index === chunk.index && c.offset === chunk.offset)
        );
      }
      return [...prev, { index: chunk.index, id: chunk.id, offset: chunk.offset }];
    });
  };

  const startResize = (dir: ResizeDir) => (e: React.MouseEvent) => {
    if (e.buttons !== 1 || isMaximized) return;
    e.preventDefault();
    try {
      void getCurrentWindow().startResizeDragging(dir);
    } catch {}
  };

  return (
    <div
      className={`h-screen w-screen flex flex-col bg-[#191919] text-[#f3f3f3] relative overflow-hidden ${
        isMaximized ? "" : "border border-[#323232]"
      }`}
    >
      {/* Frameless Window Edge & Corner Resize Handles (when not maximized) */}
      {!isMaximized && (
        <>
          <div onMouseDown={startResize("North")} className="fixed top-0 left-2 right-2 h-[3px] z-50 cursor-n-resize" />
          <div onMouseDown={startResize("South")} className="fixed bottom-0 left-2 right-2 h-[3px] z-50 cursor-s-resize" />
          <div onMouseDown={startResize("West")} className="fixed top-2 bottom-2 left-0 w-[3px] z-50 cursor-w-resize" />
          <div onMouseDown={startResize("East")} className="fixed top-2 bottom-2 right-0 w-[3px] z-50 cursor-e-resize" />
          <div onMouseDown={startResize("NorthWest")} className="fixed top-0 left-0 w-2 h-2 z-50 cursor-nw-resize" />
          <div onMouseDown={startResize("NorthEast")} className="fixed top-0 right-0 w-2 h-2 z-50 cursor-ne-resize" />
          <div onMouseDown={startResize("SouthWest")} className="fixed bottom-0 left-0 w-2 h-2 z-50 cursor-sw-resize" />
          <div onMouseDown={startResize("SouthEast")} className="fixed bottom-0 right-0 w-2 h-2 z-50 cursor-se-resize" />
        </>
      )}

      <WindowTitleBar isMaximized={isMaximized} />

      <TopBar
        activeFilePath={selectedPath}
        hasActiveFile={Boolean(inspection)}
        queueCount={queue.length}
        viewMode={viewMode}
        detailsOpen={detailsOpen}
        pendingEditCount={pendingEditCount}
        onSetViewMode={setViewMode}
        onToggleDetails={() => setDetailsOpen((o) => !o)}
        onOpenAbout={() => setAboutOpen(true)}
        onOpenFiles={() => void handleOpenFiles()}
        onOpenFolder={() => void handleOpenFolder()}
        onClearQueue={() => {
          setQueue([]);
          setSelectedPath(null);
          setInspection(null);
          resetStagedEdits();
        }}
        onTriggerPreset={handleTriggerPreset}
        onReviewCustomEdits={handleReviewCustomEdits}
        onDiscardEdits={resetStagedEdits}
      />

      {errorBanner && (
        <div className="px-4 py-1.5 bg-[#2e1e1f] border-b border-[#523033] text-[12px] text-[#f2b8b5] flex items-center justify-between">
          <span>{errorBanner}</span>
          <button
            onClick={() => setErrorBanner(null)}
            className="text-[#f28b82] hover:underline cursor-pointer"
          >
            Dismiss
          </button>
        </div>
      )}

      <div className="flex-1 flex min-h-0 overflow-hidden">
        {queue.length > 0 && viewMode === "single" && (
          <QueueSidebar
            items={queue}
            selectedPath={selectedPath}
            onSelect={(p) => {
              void loadInspection(p);
            }}
            onRemove={(p) => {
              setQueue((prev) => prev.filter((x) => x.path !== p));
              if (selectedPath === p) {
                setSelectedPath(null);
                setInspection(null);
              }
            }}
          />
        )}

        {!splashReady ? (
          <main className="flex-1 flex flex-col items-center justify-center bg-[#191919] gap-3">
            <BrandMark size={64} />
            <div className="text-[15px] font-semibold text-[#f3f3f3]">WhatsMeta</div>
            <div className="text-[12px] text-[#969696]">Initializing forensic engines...</div>
          </main>
        ) : queue.length === 0 ? (
          <main className="flex-1 flex items-center justify-center p-8 bg-[#191919]">
            <div className="max-w-lg w-full rounded-[6px] border border-[#323232] bg-[#202020] overflow-hidden">
              <div className="px-5 py-4 border-b border-[#2d2d2d] flex items-center gap-3.5">
                <BrandMark size={40} />
                <div>
                  <h1 className="text-[15px] font-semibold text-[#f3f3f3]">
                    WhatsMeta — Forensic Image &amp; AI Metadata Utility
                  </h1>
                  <p className="text-[12px] text-[#969696] mt-0.5">
                    Open files, select a directory, or drag and drop images anywhere in this window.
                  </p>
                </div>
              </div>

              <div className="p-5 space-y-4">
                <div className="flex items-center gap-2">
                  <button
                    onClick={() => void handleOpenFiles()}
                    className="h-8 px-4 rounded-[4px] bg-[#0078d4] hover:bg-[#1984d8] text-white text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
                  >
                    <FilePlus className="w-3.5 h-3.5" />
                    Open Files...
                  </button>
                  <button
                    onClick={() => void handleOpenFolder()}
                    className="h-8 px-4 rounded-[4px] bg-[#2d2d2d] hover:bg-[#383838] border border-[#3d3d3d] text-[#f3f3f3] text-[12px] font-medium flex items-center gap-1.5 cursor-pointer"
                  >
                    <FolderOpen className="w-3.5 h-3.5" />
                    Open Folder...
                  </button>
                </div>

                <div className="border border-[#2f2f2f] rounded-[4px] bg-[#1b1b1b] text-[11.5px]">
                  <table className="w-full text-left border-collapse">
                    <tbody className="divide-y divide-[#282828]">
                      <tr>
                        <td className="py-1.5 px-3 text-[#969696] w-36">Image Formats</td>
                        <td className="py-1.5 px-3 text-[#d4d4d4]">
                          PNG, JPEG, WebP, GIF, AVIF, HEIC, JXL, TIFF, RAW (CR2/CR3/NEF/ARW/DNG), PSD, TGA, DDS, BMP, SVG, EXR
                        </td>
                      </tr>
                      <tr>
                        <td className="py-1.5 px-3 text-[#969696]">Metadata Schemas</td>
                        <td className="py-1.5 px-3 text-[#d4d4d4]">
                          EXIF, XMP, IPTC, MakerNotes, ICC Profiles, Photoshop 8BIM, PNG Chunks, Trailing EOF, NTFS Zone.Identifier
                        </td>
                      </tr>
                      <tr>
                        <td className="py-1.5 px-3 text-[#969696]">AI &amp; Steganography</td>
                        <td className="py-1.5 px-3 text-[#d4d4d4]">
                          Automatic1111, ComfyUI Workflows, NovelAI, InvokeAI, Midjourney, C2PA Content Credentials, Stealth LSB Alpha/RGB
                        </td>
                      </tr>
                      <tr>
                        <td className="py-1.5 px-3 text-[#969696]">Shortcuts</td>
                        <td className="py-1.5 px-3 font-mono-tech text-[#c8c8c8]">
                          Ctrl+O Open · Ctrl+Shift+O Folder · Ctrl+S Save / Strip
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          </main>
        ) : viewMode === "batch" ? (
          <BatchStudio
            items={queue}
            outputOptions={outputOptions}
            onChangeOutput={setOutputOptions}
            onInspectItem={(p) => {
              setViewMode("single");
              void loadInspection(p);
            }}
          />
        ) : loading && !inspection ? (
          <div className="flex-1 flex items-center justify-center text-[13px] text-[#c8c8c8] bg-[#191919]">
            Inspecting containers, ExifTool metadata, C2PA credentials, and Stealth LSB...
          </div>
        ) : inspection ? (
          <>
            <main className="flex-1 flex flex-col min-w-0 bg-[#191919]">
              {/* Visual Studio-style Document Tabs */}
              <div className="h-8 bg-[#202020] border-b border-[#323232] flex items-end justify-between select-none shrink-0">
                <div className="flex items-end h-full">
                  <DocTab
                    active={activeTab === "overview"}
                    onClick={() => setActiveTab("overview")}
                    label="Forensic Report & AI"
                    badge={inspection.ai.detected ? inspection.ai.generators.length : undefined}
                  />
                  <DocTab
                    active={activeTab === "all"}
                    onClick={() => setActiveTab("all")}
                    label="All Metadata"
                    badge={inspection.tags.length}
                  />
                  <DocTab
                    active={activeTab === "containers"}
                    onClick={() => setActiveTab("containers")}
                    label="Container Structure & Hex"
                    badge={inspection.containers.chunks.length}
                  />
                </div>
                {loading && (
                  <span className="text-[11px] text-[#969696] px-3 pb-1.5">
                    Refreshing...
                  </span>
                )}
              </div>

              <div className="flex-1 min-h-0 overflow-hidden">
                {activeTab === "overview" && (
                  <AiOverviewTab
                    data={inspection}
                    stripStealthLsb={stripStealthLsb}
                    stripNtfsAds={stripNtfsAds}
                    onToggleStealthLsb={setStripStealthLsb}
                    onToggleNtfsAds={setStripNtfsAds}
                    onStageTagEdits={(ops) => {
                      setPendingTagOps((prev) => {
                        const next = new Map(prev);
                        for (const op of ops) next.set(op.writable_key, op);
                        return next;
                      });
                    }}
                    onStagePngEdits={(edits) => {
                      setPendingPngEdits((prev) => {
                        const map = new Map(prev.map((e) => [e.keyword, e]));
                        for (const ed of edits) map.set(ed.keyword, ed);
                        return Array.from(map.values());
                      });
                    }}
                    onTriggerPreset={handleTriggerPreset}
                  />
                )}

                {activeTab === "all" && (
                  <AllMetadataTab
                    tags={inspection.tags}
                    pendingOps={pendingTagOps}
                    onUpdateOp={(op) => {
                      setPendingTagOps((prev) => {
                        const next = new Map(prev);
                        next.set(op.writable_key, op);
                        return next;
                      });
                    }}
                    onClearOp={(key) => {
                      setPendingTagOps((prev) => {
                        const next = new Map(prev);
                        next.delete(key);
                        return next;
                      });
                    }}
                  />
                )}

                {activeTab === "containers" && (
                  <ContainerHexTab
                    data={inspection}
                    chunkRemovals={chunkRemovals}
                    stripTrailing={stripTrailing}
                    onToggleChunkRemoval={handleToggleChunkRemoval}
                    onToggleTrailing={setStripTrailing}
                  />
                )}
              </div>
            </main>

            {detailsOpen && (
              <ImagePreviewPane data={inspection} refreshTick={refreshTick} />
            )}
          </>
        ) : null}
      </div>

      <StatusBar
        health={health}
        queueCount={queue.length}
        inspection={inspection}
        loading={loading}
        pendingEditCount={pendingEditCount}
        updater={updaterSnap}
        onOpenUpdater={() => setUpdaterOpen(true)}
      />

      {isDragging && (
        <div className="fixed inset-0 z-50 bg-[#191919]/90 border-2 border-dashed border-[#0078d4] flex items-center justify-center pointer-events-none">
          <div className="px-6 py-4 rounded-[6px] bg-[#242424] border border-[#3d3d3d] text-center">
            <div className="text-[14px] font-semibold text-[#f3f3f3]">
              Drop Images or Folders to Inspect
            </div>
            <div className="text-[12px] text-[#969696] mt-0.5">
              Release to scan metadata, AI provenance, and binary containers
            </div>
          </div>
        </div>
      )}

      {modalPlan && modalDiff && selectedPath && (
        <DiffSaveModal
          filePath={selectedPath}
          plan={modalPlan}
          diff={modalDiff}
          outputOptions={outputOptions}
          onChangePlan={(nextPlan) => {
            setModalPlan(nextPlan);
            void api.previewDiff(selectedPath, nextPlan).then(setModalDiff);
          }}
          onChangeOutput={setOutputOptions}
          onClose={() => {
            setModalPlan(null);
            setModalDiff(null);
          }}
          onConfirmApply={handleConfirmApply}
        />
      )}

      {aboutOpen && (
        <AboutModal
          health={health}
          onOpenUpdates={() => setUpdaterOpen(true)}
          onClose={() => setAboutOpen(false)}
        />
      )}

      {updaterOpen && updaterSnap && (
        <UpdaterModal
          snapshot={updaterSnap}
          onUpdateSnapshot={setUpdaterSnap}
          onClose={() => setUpdaterOpen(false)}
        />
      )}
    </div>
  );
}

function DocTab({
  active,
  onClick,
  label,
  badge,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
  badge?: number;
}) {
  return (
    <button
      onClick={onClick}
      className={`h-full px-3.5 text-[12px] flex items-center gap-2 border-r border-[#2d2d2d] cursor-pointer transition-colors ${
        active
          ? "bg-[#191919] text-[#f3f3f3] font-medium border-t-2 border-t-[#60cdff]"
          : "bg-[#202020] text-[#969696] hover:bg-[#272727] hover:text-[#e0e0e0] border-t-2 border-t-transparent"
      }`}
    >
      <span>{label}</span>
      {badge !== undefined && (
        <span className="font-mono-tech text-[10.5px] px-1.5 py-[1px] rounded-[3px] bg-[#2a2a2a] text-[#c8c8c8]">
          {badge}
        </span>
      )}
    </button>
  );
}
