import React, { useEffect, useRef, useState } from "react";
import { FORMAT_ACCENT, formatBytes, formatDuration } from "../lib/fileTypes";
import { isTauriEnv, toAssetUrl, vaultApi } from "../lib/tauri";
import type { Asset } from "../types/vault";
import { AssetThumbnail } from "./AssetCard";

interface InCanvasViewerProps {
  asset: Asset;
  onBack: () => void;
  onPrev: () => void;
  onNext: () => void;
  onOpenDefault: (asset: Asset) => void;
  onStartPointerDrag: (e: React.MouseEvent, ids: string[]) => void;
  onContextMenu: (e: React.MouseEvent, asset: Asset, hasLiveVideoFrame: boolean) => void;
  onRegisterVideoCapture: (fn: (() => string | null) | null) => void;
}

export const InCanvasViewer: React.FC<InCanvasViewerProps> = ({
  asset,
  onBack,
  onPrev,
  onNext,
  onOpenDefault,
  onStartPointerDrag,
  onContextMenu,
  onRegisterVideoCapture,
}) => {
  const accent = FORMAT_ACCENT[asset.format] ?? "#60a5fa";
  const mediaUrl = toAssetUrl(asset.absPath);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const [videoError, setVideoError] = useState(false);
  const [textContent, setTextContent] = useState<string>("");
  const [modelAngle, setModelAngle] = useState(24);

  useEffect(() => {
    setVideoError(false);
    setTextContent("");
    if (
      asset.fileType === "doc" &&
      ["TXT", "MD", "JSON", "CSV", "YAML", "YML"].includes(asset.format)
    ) {
      if (isTauriEnv()) {
        vaultApi
          .readTextPreview(asset.absPath)
          .then(setTextContent)
          .catch(() => setTextContent(""));
      } else {
        setTextContent(asset.demoText ?? "");
      }
    }
  }, [asset]);

  useEffect(() => {
    if (asset.fileType === "video") {
      onRegisterVideoCapture(() => {
        const v = videoRef.current;
        if (!v || v.videoWidth === 0 || v.videoHeight === 0) return null;
        const canvas = document.createElement("canvas");
        canvas.width = v.videoWidth;
        canvas.height = v.videoHeight;
        const ctx = canvas.getContext("2d");
        if (!ctx) return null;
        ctx.drawImage(v, 0, 0, canvas.width, canvas.height);
        return canvas.toDataURL("image/png");
      });
    } else {
      onRegisterVideoCapture(null);
    }
    return () => onRegisterVideoCapture(null);
  }, [asset, onRegisterVideoCapture]);

  const hasLiveVideo = asset.fileType === "video" && Boolean(mediaUrl) && !videoError;

  return (
    <div
      className="flex-1 flex flex-col min-h-0 min-w-0 bg-[#141418]"
      onContextMenu={(e) => {
        e.preventDefault();
        onContextMenu(e, asset, hasLiveVideo);
      }}
    >
      {/* Slim In-Canvas Header */}
      <div className="h-10 px-3.5 border-b border-white/8 bg-[#1b1b20] flex items-center justify-between gap-2 shrink-0 select-none text-xs">
        <div className="flex items-center gap-2 min-w-0">
          <button
            type="button"
            onClick={onBack}
            className="h-6 px-2 rounded-md bg-white/6 hover:bg-white/12 border border-white/10 flex items-center gap-1 shrink-0 transition-colors"
          >
            <span>←</span>
            <span>返回</span>
          </button>
          <span className="inline-flex items-center gap-1 font-mono px-1.5 py-0.5 rounded bg-white/5 border border-white/10 shrink-0">
            <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
            {asset.format}
          </span>
          <span className="font-medium truncate text-zinc-100">{asset.name}</span>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          <button
            type="button"
            onClick={onPrev}
            title="上一个 (←)"
            className="w-6 h-6 rounded-md bg-white/6 hover:bg-white/12 border border-white/10"
          >
            ‹
          </button>
          <button
            type="button"
            onClick={onNext}
            title="下一个 (→)"
            className="w-6 h-6 rounded-md bg-white/6 hover:bg-white/12 border border-white/10"
          >
            ›
          </button>
        </div>
      </div>

      {/* Stage Body */}
      <div className="flex-1 min-h-0 p-4 flex flex-col items-center justify-center overflow-hidden">
        {/* Video Player */}
        {asset.fileType === "video" && (
          <>
            {mediaUrl && !videoError ? (
              <div
                onMouseDown={(e) => {
                  if (e.button === 0 && e.target === e.currentTarget) {
                    onStartPointerDrag(e, [asset.id]);
                  }
                }}
                className="w-full h-full max-w-5xl flex items-center justify-center"
              >
                <video
                  ref={videoRef}
                  src={mediaUrl}
                  controls
                  autoPlay
                  playsInline
                  onError={() => setVideoError(true)}
                  className="max-w-full max-h-full rounded-xl border border-white/10 bg-black shadow-xl"
                />
              </div>
            ) : (
              /* Clean Unsupported-Codec / Demo Fallback (matching Eagle's style in user's screenshot) */
              <div
                onMouseDown={(e) => {
                  if (e.button === 0) onStartPointerDrag(e, [asset.id]);
                }}
                className="flex flex-col items-center justify-center gap-4 text-center max-w-md cursor-grab active:cursor-grabbing"
              >
                <div className="w-56 aspect-video rounded-xl overflow-hidden border border-white/10 shadow-xl">
                  <AssetThumbnail asset={asset} />
                </div>
                <div className="space-y-1">
                  <div className="text-sm font-semibold text-zinc-100">{asset.name}</div>
                  <div className="text-xs text-zinc-400">
                    {mediaUrl
                      ? "无法在内置播放器解码该视频编码，可调用系统默认/专业播放器打开"
                      : `${asset.codec ?? asset.format} · ${formatDuration(asset.durationSec)} · ${formatBytes(asset.sizeBytes)}`}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => onOpenDefault(asset)}
                  className="px-4 py-2 rounded-lg bg-white/8 hover:bg-white/14 border border-white/12 text-xs font-medium text-zinc-100 transition-colors"
                >
                  在默认应用打开
                </button>
              </div>
            )}
          </>
        )}

        {/* Image Stage */}
        {asset.fileType === "image" && (
          <div
            onMouseDown={(e) => {
              if (e.button === 0) onStartPointerDrag(e, [asset.id]);
            }}
            className="w-full h-full flex items-center justify-center cursor-grab active:cursor-grabbing"
          >
            {mediaUrl ? (
              <img
                src={mediaUrl}
                alt={asset.name}
                draggable={false}
                className={`max-w-full max-h-full object-contain rounded-xl border border-white/10 ${
                  asset.format === "PNG" || asset.format === "SVG" ? "checker-bg" : ""
                }`}
              />
            ) : (
              <div className="w-full max-w-3xl aspect-video rounded-xl overflow-hidden border border-white/10">
                <AssetThumbnail asset={asset} />
              </div>
            )}
          </div>
        )}

        {/* Audio Player */}
        {asset.fileType === "audio" && (
          <div
            onMouseDown={(e) => {
              if (e.button === 0) onStartPointerDrag(e, [asset.id]);
            }}
            className="w-full max-w-xl rounded-2xl border border-white/10 bg-[#1e1e23] p-6 space-y-4 cursor-grab"
          >
            <div className="h-24 rounded-xl overflow-hidden border border-white/8">
              <AssetThumbnail asset={asset} />
            </div>
            {mediaUrl ? (
              <audio src={mediaUrl} controls autoPlay className="w-full" />
            ) : (
              <div className="text-center text-xs text-zinc-400">
                {asset.name} · {formatBytes(asset.sizeBytes)}
              </div>
            )}
          </div>
        )}

        {/* 3D Model Wireframe Stage */}
        {asset.fileType === "model3d" && (
          <div
            onMouseDown={(e) => {
              if (e.button === 0) onStartPointerDrag(e, [asset.id]);
            }}
            className="w-full max-w-3xl flex-1 rounded-2xl border border-white/10 bg-[#1a1d24] grid-3d-bg flex flex-col items-center justify-center gap-4 p-6 cursor-grab"
          >
            <svg
              className="w-40 h-40 transition-transform"
              style={{ transform: `rotate(${modelAngle}deg)` }}
              viewBox="0 0 120 120"
              fill="none"
              stroke={accent}
              strokeWidth="1.6"
            >
              <polygon
                points="60,12 104,36 104,84 60,108 16,84 16,36"
                fill={accent}
                fillOpacity="0.08"
              />
              <polyline points="16,36 60,60 104,36" />
              <line x1="60" y1="60" x2="60" y2="108" />
            </svg>
            <div className="flex items-center gap-3 text-xs font-mono text-zinc-400">
              <input
                type="range"
                min={0}
                max={360}
                value={modelAngle}
                onChange={(e) => setModelAngle(Number(e.target.value))}
                className="w-36 accent-sky-400"
              />
              <button
                type="button"
                onClick={() => onOpenDefault(asset)}
                className="px-3 py-1 rounded-md bg-white/8 hover:bg-white/14 text-zinc-100"
              >
                用 Blender / 默认应用打开
              </button>
            </div>
          </div>
        )}

        {/* Text / Document / Project Stage */}
        {(asset.fileType === "doc" || asset.fileType === "project") && (
          <>
            {["TXT", "MD", "JSON", "CSV", "YAML", "YML"].includes(asset.format) ? (
              <div
                onMouseDown={(e) => {
                  if (e.button === 0) onStartPointerDrag(e, [asset.id]);
                }}
                className="w-full max-w-3xl flex-1 rounded-2xl border border-white/10 bg-[#1d1d22] p-5 overflow-y-auto font-mono text-xs text-zinc-200 leading-relaxed whitespace-pre-wrap cursor-grab"
              >
                {textContent || "空文件"}
              </div>
            ) : asset.format === "PDF" && mediaUrl ? (
              <iframe
                src={mediaUrl}
                title={asset.name}
                className="w-full h-full max-w-4xl rounded-xl border border-white/10 bg-white"
              />
            ) : (
              <div
                onMouseDown={(e) => {
                  if (e.button === 0) onStartPointerDrag(e, [asset.id]);
                }}
                className="w-full max-w-md rounded-2xl border border-white/10 bg-[#1d1d22] p-6 flex flex-col items-center gap-4 text-center cursor-grab"
              >
                <div className="w-48 aspect-[4/3] rounded-xl overflow-hidden border border-white/10">
                  <AssetThumbnail asset={asset} />
                </div>
                <div className="space-y-1">
                  <div className="text-sm font-semibold text-zinc-100">{asset.name}</div>
                  <div className="text-xs font-mono text-zinc-400">
                    {asset.format} · {formatBytes(asset.sizeBytes)}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => onOpenDefault(asset)}
                  className="px-4 py-2 rounded-lg bg-white/8 hover:bg-white/14 border border-white/12 text-xs font-medium text-zinc-100"
                >
                  在默认应用打开
                </button>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
};
