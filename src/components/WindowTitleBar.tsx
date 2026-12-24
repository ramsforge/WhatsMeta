import { getCurrentWindow } from "@tauri-apps/api/window";
import { BrandMark } from "./BrandMark";

interface WindowTitleBarProps {
  isMaximized: boolean;
}

export function WindowTitleBar({ isMaximized }: WindowTitleBarProps) {
  const handleTitleMouseDown = (e: React.MouseEvent<HTMLDivElement>) => {
    if (e.buttons !== 1) return;
    try {
      const win = getCurrentWindow();
      if (e.detail === 2) {
        void win.toggleMaximize();
      } else {
        void win.startDragging();
      }
    } catch {
      // Ignore outside Tauri runtime
    }
  };

  const minimize = () => {
    try {
      void getCurrentWindow().minimize();
    } catch {}
  };

  const toggleMaximize = () => {
    try {
      void getCurrentWindow().toggleMaximize();
    } catch {}
  };

  const close = () => {
    try {
      void getCurrentWindow().close();
    } catch {}
  };

  return (
    <div
      onMouseDown={handleTitleMouseDown}
      className="h-8 bg-[#202020] flex items-center justify-between select-none shrink-0"
    >
      {/* Left: subtle WhatsMeta icon + name (draggable) */}
      <div className="px-3 flex items-center gap-2 pointer-events-none">
        <BrandMark size={15} />
        <span className="text-[11.5px] font-medium text-[#b8b8b8] tracking-tight">
          WhatsMeta
        </span>
      </div>

      {/* Center: seamless drag region */}
      <div className="flex-1 h-full" />

      {/* Right: Windows 10/11 caption controls */}
      <div
        className="flex items-center h-full shrink-0"
        onMouseDown={(e) => e.stopPropagation()}
      >
        <button
          type="button"
          onClick={minimize}
          aria-label="Minimize"
          title="Minimize"
          className="w-[46px] h-full flex items-center justify-center text-[#c8c8c8] hover:bg-[#2d2d2d] active:bg-[#363636] transition-colors cursor-default"
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <line
              x1="1"
              y1="5"
              x2="9"
              y2="5"
              stroke="currentColor"
              strokeWidth="1.1"
            />
          </svg>
        </button>

        <button
          type="button"
          onClick={toggleMaximize}
          aria-label={isMaximized ? "Restore" : "Maximize"}
          title={isMaximized ? "Restore" : "Maximize"}
          className="w-[46px] h-full flex items-center justify-center text-[#c8c8c8] hover:bg-[#2d2d2d] active:bg-[#363636] transition-colors cursor-default"
        >
          {isMaximized ? (
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
              <path
                d="M3 2.5V1.5H8.5V7H7.5"
                stroke="currentColor"
                strokeWidth="1.1"
                fill="none"
              />
              <rect
                x="1.5"
                y="3"
                width="6"
                height="5.5"
                stroke="currentColor"
                strokeWidth="1.1"
                fill="none"
              />
            </svg>
          ) : (
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
              <rect
                x="1.5"
                y="1.5"
                width="7"
                height="7"
                stroke="currentColor"
                strokeWidth="1.1"
                fill="none"
              />
            </svg>
          )}
        </button>

        <button
          type="button"
          onClick={close}
          aria-label="Close"
          title="Close"
          className="w-[46px] h-full flex items-center justify-center text-[#c8c8c8] hover:bg-[#c42b1c] hover:text-white active:bg-[#a62216] transition-colors cursor-default"
        >
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
            <path
              d="M2 2L8 8M8 2L2 8"
              stroke="currentColor"
              strokeWidth="1.15"
            />
          </svg>
        </button>
      </div>
    </div>
  );
}
