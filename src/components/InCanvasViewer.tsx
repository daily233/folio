import { VideoControls } from "./VideoControls";
import {useVideoScrub} from "../lib/useVideoScrub";
import { DocumentViewer } from "./DocumentViewer";
import React, { useEffect, useRef, useState } from "react";
import { FORMAT_ACCENT, formatBytes, formatDuration } from "../lib/fileTypes";
import { cachedVideoSource, toAssetUrl, videoPoster, videoSource } from "../lib/tauri";
import type { Asset, DocumentSummary } from "../types/vault";
import { AssetThumbnail } from "./AssetCard";

interface InCanvasViewerProps {
  menuOpen: boolean;
  asset: Asset;
  onSummary: (info: DocumentSummary) => void;
  onBack: () => void;
  onPrev: () => void;
  onNext: () => void;
  onOpenDefault: (asset: Asset) => void;
  onStartPointerDrag: (e: React.MouseEvent, ids: string[]) => void;
  onContextMenu: (e: React.MouseEvent, asset: Asset, hasLiveVideoFrame: boolean) => void;
  onRegisterVideoCapture: (fn: (() => string | null) | null) => void;
}

export const InCanvasViewer: React.FC<InCanvasViewerProps> = ({
  asset, onSummary,
  onBack,
  onPrev,
  onNext,
  onOpenDefault,
  onStartPointerDrag,
  onContextMenu,
  menuOpen,
  onRegisterVideoCapture,
}) => {
  const accent = FORMAT_ACCENT[asset.format] ?? "#60a5fa";
  const video = asset.fileType === "video";
  const zoomable = video || asset.fileType === "image";
  const [source, setSource] = useState<string | null | undefined>();
  const stream = video ? cachedVideoSource(asset.id) : undefined;
  const mediaUrl = video ? stream ?? source : toAssetUrl(asset.absPath);
  const posterUrl = video ? videoPoster(asset.id, asset.coverPath) : undefined;
  const stage = useRef<HTMLDivElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);
  const container = useRef<HTMLDivElement>(null);
  const [full, setFull] = useState(false);
  useEffect(() => {
    const change = () => setFull(!!document.fullscreenElement && document.fullscreenElement === container.current);
    document.addEventListener("fullscreenchange", change);
    return () => document.removeEventListener("fullscreenchange", change);
  }, []);
  function toggle() {
    const v = videoRef.current;
    if (v) v.paused ? void v.play().catch(() => {}) : v.pause();
  }
  const scrub = useVideoScrub(() => videoRef.current ? [videoRef.current] : [], toggle);
  const imageRef = useRef<HTMLImageElement>(null);

  const [ready, setReady] = useState(false);
  const [{ scale, x, y }, setView] = useState({ scale: 1, x: 0, y: 0 });
  const drag = useRef<{ x: number; y: number } | null>(null);
  const zoom = React.useCallback((value: number, relative = false) => {
    setView(prev => {
      const next = Math.min(4, Math.max(0.5, relative ? prev.scale * value : value));
      const ratio = next > 1 ? next / prev.scale : 0;
      return { scale: next, x: prev.x * ratio, y: prev.y * ratio };
    });
  }, []);
  const original = () => {
    const v = videoRef.current;
    const img = imageRef.current;
    const media = v ?? img;
    if (!media?.clientWidth || !media.clientHeight) return;
    const width = v?.videoWidth ?? img?.naturalWidth;
    const height = v?.videoHeight ?? img?.naturalHeight;
    if (width && height) zoom(Math.max(width / media.clientWidth, height / media.clientHeight));
  };
  const fullscreen = async () => {
    const player = container.current;
    if (!player) return;
    if (document.fullscreenElement) await document.exitFullscreen();
    else await player.requestFullscreen();
  };
  const mediaStyle = {
    transform: `translate(${x}px, ${y}px) scale(${scale})`,
    cursor: scale > 1 ? "grab" : undefined,
  };
  const [videoError, setVideoError] = useState(false);
  const [modelAngle, setModelAngle] = useState(24);

  useEffect(() => {
    if (!video || stream) return;
    let live = true;
    void videoSource(asset.id, asset.absPath).then(url => { if (live) setSource(url); });
    return () => { live = false; };
  }, [video, stream, asset.id, asset.absPath]);

  useEffect(() => {
    if (!video) return;
    const keydown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (menuOpen || e.ctrlKey || e.metaKey || e.altKey || (e.key.toLowerCase() !== "f" && e.code !== "Space")
          || target.isContentEditable || target.closest?.("input:not([type=range]),textarea,select")
          || stage.current?.closest("[inert]")) return;
      e.preventDefault();
      if (e.repeat) return;
      if (e.code === "Space") return toggle();
      void fullscreen().catch(() => onOpenDefault(asset));
    };
    window.addEventListener("keydown", keydown);
    return () => window.removeEventListener("keydown", keydown);
  }, [video, asset, onOpenDefault, menuOpen]);

  useEffect(() => {
    const node = stage.current;
    if (!node || !zoomable || videoError) return;
    const wheel = (e: WheelEvent) => {
      if (video && !e.ctrlKey) return;
      e.preventDefault();
      const delta = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? node.clientHeight : 1);
      zoom(Math.exp(-delta * 0.002), true);
    };
    node.addEventListener("wheel", wheel, { passive: false });
    return () => node.removeEventListener("wheel", wheel);
  }, [video, zoomable, videoError, zoom]);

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

  const hasLiveVideo = asset.fileType === "video" && Boolean(mediaUrl) && ready && !videoError;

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
          <span className="hidden lg:inline-flex items-center gap-1 font-mono px-1.5 py-0.5 rounded bg-white/5 border border-white/10 shrink-0">
            <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
            {asset.format}
          </span>
          <span onMouseDown={e => onStartPointerDrag(e, [asset.id])}
            className="font-medium truncate text-zinc-100 cursor-grab">{asset.name}</span>
        </div>

        <div className="flex items-center gap-1 shrink-0">
          {zoomable && mediaUrl && !videoError && (
            <div className="flex items-center gap-0.5 tabular-nums [&>button]:rounded [&>button]:px-1.5 [&>button]:h-6 [&>button:hover]:bg-white/10">
              <button onClick={() => zoom(1)}>适应</button>
              <button aria-label="缩小" onClick={() => zoom(0.8, true)}>−</button>
              <span className="w-9 text-center">{Math.round(scale * 100)}%</span>
              <button aria-label="放大" onClick={() => zoom(1.25, true)}>+</button>
              <button onClick={original} title="原尺寸">1:1</button>
            </div>
          )}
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
      <div
        ref={stage}
        className="relative flex-1 min-h-0 p-2 flex flex-col items-center justify-center overflow-hidden"
        onDoubleClick={e => {
          if (!zoomable || !mediaUrl || videoError || document.fullscreenElement) return;
          e.preventDefault();
          zoom(scale === 1 ? 2 : 1);
        }}
        onPointerDown={e => {
          if (scale <= 1 || e.button !== 0 || videoError || document.fullscreenElement) return;
          e.preventDefault();
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { x: e.clientX - x, y: e.clientY - y };
        }}
        onPointerMove={e => {
          if (!drag.current || !e.currentTarget.hasPointerCapture(e.pointerId)) return;
          setView({ scale, x: e.clientX - drag.current.x, y: e.clientY - drag.current.y });
        }}
        onLostPointerCapture={() => { drag.current = null; }}
      >
        {/* Video Player */}
        {asset.fileType === "video" && (
          <>
            {mediaUrl !== null && !videoError ? (
              <div ref={container} className="relative w-full h-full flex items-center justify-center fullscreen:bg-black">
                {!ready && <span className="pointer-events-none absolute top-2 right-2 z-10 rounded bg-black/50 px-2 py-1 text-[11px] text-zinc-300">加载中…</span>}
                {mediaUrl && <video
                  ref={videoRef}
                  crossOrigin="anonymous"
                  src={mediaUrl}
                  poster={posterUrl}
                  autoPlay
                  playsInline
                  onLoadedData={() => setReady(true)}
                  onError={() => setVideoError(true)}
                  style={full ? undefined : mediaStyle}
                  className="w-full h-full object-contain"
                />}
                {ready && (scale === 1 || full) && <div className="absolute inset-0 touch-none" style={{cursor: scrub.hud ? "ew-resize" : "pointer"}} {...scrub.handlers}><div className="absolute inset-0 bottom-20 pointer-events-none">{scrub.hud}</div></div>}
                {ready && videoRef.current && <VideoControls video={videoRef.current} full={full}
                  toggle={toggle} scrubbing={!!scrub.hud}
                  fullscreen={() => void fullscreen().catch(() => onOpenDefault(asset))} />}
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
              if (scale === 1 && e.button === 0) onStartPointerDrag(e, [asset.id]);
            }}
            className="w-full h-full flex items-center justify-center cursor-grab active:cursor-grabbing"
          >
            {mediaUrl ? (
              <img
                ref={imageRef}
                style={mediaStyle}
                src={mediaUrl}
                alt={asset.name}
                draggable={false}
                className={`w-full h-full object-contain ${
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

        {asset.fileType === "doc" && (
          <DocumentViewer key={asset.absPath + asset.modifiedAt} asset={asset} onSummary={onSummary}
            onOpen={() => onOpenDefault(asset)} />
        )}
        {asset.fileType === "project" && (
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
      </div>
    </div>
  );
};
