import React, { useEffect, useRef, useState } from "react";
import { FORMAT_ACCENT, formatBytes, formatDuration } from "../lib/fileTypes";
import { isTauriEnv, thumbnailSource, toAssetUrl, vaultApi, videoSource } from "../lib/tauri";
import type { Asset } from "../types/vault";

interface AssetThumbnailProps {
  asset: Asset;
  compact?: boolean;
  mini?: boolean;
}

// One mounted instance per source revision, including manually replaced covers.
function LocalThumbnail({ asset, mini, revision }: AssetThumbnailProps & { revision: string }) {
  const video = asset.fileType === "video";
  const auto = video && !asset.coverPath;
  const frame = useRef<HTMLDivElement>(null);
  const player = useRef<HTMLVideoElement>(null);
  const capturing = useRef(false);
  const staticReady = useRef(false);
  const [nearby, setNearby] = useState(false);
  const [thumb, setThumb] = useState<string>();
  const [miss, setMiss] = useState(false);
  const [media, setMedia] = useState<string>();
  const [scrub, setScrub] = useState<number>();
  const decoding = auto && nearby && (miss || scrub !== undefined);

  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => {
      setNearby(entry.isIntersecting);
      if (!entry.isIntersecting) setScrub(undefined);
    }, { rootMargin: "160px" });
    observer.observe(frame.current!);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    let live = true;
    if (nearby && !thumb && !miss) {
      void thumbnailSource(asset.id, revision).then(url => {
        if (live) setThumb(url);
      }).catch(() => { if (live) setMiss(true); });
    }
    return () => { live = false; };
  }, [asset.id, revision, nearby, thumb, miss]);

  useEffect(() => {
    if (!decoding) return;
    let live = true;
    void videoSource(asset.id, asset.absPath).then(url => {
      if (live && url) setMedia(url);
    });
    return () => { live = false; };
  }, [decoding, asset.id, asset.absPath]);

  const capture = async (v: HTMLVideoElement) => {
    if (!auto || !miss || capturing.current || v.seeking || v.readyState < 2 || !v.videoWidth) return;
    capturing.current = true;
    try {
      const ratio = Math.min(1, 480 / Math.max(v.videoWidth, v.videoHeight));
      const canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.round(v.videoWidth * ratio));
      canvas.height = Math.max(1, Math.round(v.videoHeight * ratio));
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(v, 0, 0, canvas.width, canvas.height);
      const jpeg = canvas.toDataURL("image/jpeg", 0.8);
      const saved = await vaultApi.saveVideoThumbnailCache(asset.id, jpeg);
      if (saved && thumb) {
        setThumb(thumb + "-frame");
        setMiss(false);
      }
    } catch {
      // A disabled or unavailable cache leaves the live frame in place.
    } finally {
      capturing.current = false;
    }
  };

  const fallback = video ? asset.coverPath : asset.absPath;
  const url = miss ? toAssetUrl(fallback) : thumb;
  return (
    <div ref={frame} className="relative w-full h-full overflow-hidden"
      onMouseLeave={() => setScrub(undefined)}
      onMouseMove={e => {
        if (mini || !auto || miss || !staticReady.current) return;
        const rect = e.currentTarget.getBoundingClientRect();
        const pct = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
        setScrub(pct);
        const v = player.current;
        if (v && Number.isFinite(v.duration)) v.currentTime = pct * v.duration;
      }}>
      {url && <img src={url} alt={asset.name} draggable={false}
        onLoad={() => { staticReady.current = true; }}
        onError={() => { staticReady.current = false; setMiss(true); }}
        className={`w-full h-full object-cover block ${["PNG", "WEBP", "GIF"].includes(asset.format) ? "checker-bg" : ""}`} />}
      {decoding && media && (
        <video ref={player} crossOrigin="anonymous" src={media} muted playsInline preload="metadata"
          className="absolute inset-0 w-full h-full object-cover pointer-events-none"
          onLoadedMetadata={e => {
            const v = e.currentTarget;
            if (miss && !(v.duration > 0.6)) v.preload = "auto";
            if (Number.isFinite(v.duration)) {
              v.currentTime = scrub !== undefined ? scrub * v.duration
                : v.duration > 0.6 ? Math.min(0.5, v.duration * 0.1) : 0;
            }
          }}
          onLoadedData={e => void capture(e.currentTarget)}
          onSeeked={e => void capture(e.currentTarget)}
        />
      )}
      {video && !mini && <span className="absolute bottom-1.5 right-1.5 px-1.5 py-0.5 rounded bg-black/70 text-white text-[11px] font-mono leading-tight">
        {asset.durationSec ? formatDuration(asset.durationSec) : asset.format}
      </span>}
      {scrub !== undefined && <div className="absolute bottom-0 inset-x-0 h-0.5 bg-black/40">
        <div className="h-full bg-sky-400" style={{ width: `${scrub * 100}%` }} />
      </div>}
    </div>
  );
}

export const AssetThumbnail: React.FC<AssetThumbnailProps> = ({ asset, compact = false, mini = false }) => {
  const accent = FORMAT_ACCENT[asset.format] ?? "#94a3b8";
  const [generation, setGeneration] = useState(0);
  useEffect(() => {
    const refresh = () => setGeneration(n => n + 1);
    window.addEventListener("folio:cache-changed", refresh);
    return () => window.removeEventListener("folio:cache-changed", refresh);
  }, []);
  if (isTauriEnv() && (asset.fileType === "video" || asset.fileType === "image")) {
    if (asset.format === "SVG") {
      return <img src={toAssetUrl(asset.absPath)!} alt={asset.name} loading="lazy" draggable={false}
        className="w-full h-full object-cover block checker-bg" />;
    }
    const revision = [asset.sizeBytes, asset.modifiedAt, asset.coverPath, generation].join("-");
    return <LocalThumbnail key={asset.id + revision} asset={asset} mini={mini} revision={revision} />;
  }

  // Browser demo artwork (only when running Vite outside Tauri)
  if (asset.demoArt) {
    return (
      <div className="relative w-full h-full">
        {asset.demoArt === "cyber" ? (
          <svg viewBox="0 0 400 250" className="w-full h-full block object-cover" preserveAspectRatio="xMidYMid slice">
            <defs>
              <linearGradient id="d-cy" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor="#0f172a" />
                <stop offset="55%" stopColor="#1e1b4b" />
                <stop offset="100%" stopColor="#831843" />
              </linearGradient>
            </defs>
            <rect width="400" height="250" fill="url(#d-cy)" />
            <rect x="40" y="45" width="72" height="205" fill="#111827" opacity="0.9" />
            <rect x="128" y="28" width="88" height="222" fill="#1e293b" opacity="0.88" />
            <rect x="232" y="55" width="68" height="195" fill="#0f172a" opacity="0.92" />
            <rect x="144" y="54" width="16" height="72" rx="4" fill="#38bdf8" />
            <rect x="246" y="88" width="38" height="11" rx="3" fill="#f472b6" />
          </svg>
        ) : (
          <svg viewBox="0 0 400 225" className="w-full h-full block object-cover" preserveAspectRatio="xMidYMid slice">
            <defs>
              <linearGradient id="d-lq" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0%" stopColor="#1e1b4b" />
                <stop offset="100%" stopColor="#4c1d95" />
              </linearGradient>
            </defs>
            <rect width="400" height="225" fill="url(#d-lq)" />
            <ellipse cx="145" cy="112" rx="78" ry="60" fill="#a855f7" opacity="0.78" />
            <ellipse cx="268" cy="116" rx="70" ry="52" fill="#ec4899" opacity="0.65" />
          </svg>
        )}
        {!mini && asset.fileType === "video" && (
          <span className="absolute bottom-1.5 right-1.5 px-1.5 py-0.5 rounded bg-black/70 text-white text-[11px] font-mono leading-tight">
            {formatDuration(asset.durationSec)}
          </span>
        )}
      </div>
    );
  }

  // Lightweight architectural micro-cards for non-image/non-video formats (PDF/XLSX/PPTX/TXT/BLEND/WAV/PSD)
  if (mini) {
    return (
      <div className="grid h-full place-items-center border-t-2 bg-[#1e1e23] font-mono text-[10px]" style={{ borderColor: accent, color: accent }}>
        <span className="max-w-10 truncate">{asset.format}</span>
      </div>
    );
  }

  const pad = compact ? "compact-thumbnail p-1.5" : "p-3.5";

  if (asset.format === "PDF") {
    return (
      <div className={`w-full h-full bg-[#1e1e23] ${pad} flex flex-col justify-between relative overflow-hidden`}>
        <div className="absolute top-0 inset-x-0 h-[2px]" style={{ background: accent }} />
        <div className="thumbnail-heading flex items-center justify-between text-xs font-mono">
          <span className="inline-flex items-center gap-1.5 font-semibold" style={{ color: accent }}>
            <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
            PDF
          </span>
          <span className="thumbnail-size text-zinc-500">{formatBytes(asset.sizeBytes)}</span>
        </div>
        <div className="thumbnail-body my-auto py-2 space-y-2">
          <div className="w-3/4 h-2 rounded-full bg-zinc-400/25" />
          <div className="space-y-1.5">
            <div className="w-full h-1.5 rounded-full bg-zinc-500/20" />
            <div className="w-11/12 h-1.5 rounded-full bg-zinc-500/20" />
            <div className="w-2/3 h-1.5 rounded-full bg-zinc-500/15" />
          </div>
        </div>
        <div className="thumbnail-footer flex items-center gap-1.5 pt-1 border-t border-white/5">
          <span className="w-5 h-2.5 rounded-xs opacity-40" style={{ background: accent }} />
          <span className="w-10 h-1.5 rounded-full bg-zinc-500/20" />
        </div>
      </div>
    );
  }

  if (asset.format === "XLSX" || asset.format === "XLS" || asset.format === "ODS" || asset.format === "CSV") {
    return (
      <div className={`w-full h-full bg-[#1e1e23] ${pad} flex flex-col justify-between relative overflow-hidden`}>
        <div className="absolute top-0 inset-x-0 h-[2px]" style={{ background: accent }} />
        <div className="thumbnail-heading flex items-center justify-between text-xs font-mono">
          <span className="inline-flex items-center gap-1.5 font-semibold" style={{ color: accent }}>
            <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
            {asset.format}
          </span>
          <span className="thumbnail-size text-zinc-500">{formatBytes(asset.sizeBytes)}</span>
        </div>
        <div className="thumbnail-body my-auto rounded-md border border-white/10 overflow-hidden">
          <div className="grid grid-cols-3 border-b border-white/10 bg-emerald-500/15">
            <div className="h-3.5 border-r border-white/10" />
            <div className="h-3.5 border-r border-white/10" />
            <div className="h-3.5" />
          </div>
          {[0, 1, 2].map((i) => (
            <div key={i} className="grid grid-cols-3 border-b last:border-b-0 border-white/5">
              <div className="h-3.5 border-r border-white/5 px-1.5 flex items-center">
                <span className="w-6 h-1 rounded bg-zinc-500/30" />
              </div>
              <div className="h-3.5 border-r border-white/5 px-1.5 flex items-center">
                <span className="w-8 h-1 rounded bg-zinc-500/20" />
              </div>
              <div className="h-3.5 px-1.5 flex items-center">
                <span className="w-4 h-1 rounded opacity-50" style={{ background: accent }} />
              </div>
            </div>
          ))}
        </div>
      </div>
    );
  }

  if (asset.format === "PPTX" || asset.format === "PPT") {
    return (
      <div className={`w-full h-full bg-[#1e1e23] ${pad} flex flex-col justify-between relative overflow-hidden`}>
        <div className="absolute top-0 inset-x-0 h-[2px]" style={{ background: accent }} />
        <div className="thumbnail-heading flex items-center justify-between text-xs font-mono">
          <span className="inline-flex items-center gap-1.5 font-semibold" style={{ color: accent }}>
            <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
            {asset.format}
          </span>
          <span className="thumbnail-size text-zinc-500">{formatBytes(asset.sizeBytes)}</span>
        </div>
        <div className="thumbnail-body my-auto pt-1">
          <div className="w-11/12 mx-auto h-1.5 rounded-t bg-white/10" />
          <div className="rounded-md border border-white/10 bg-[#25252b] p-2.5 flex items-center gap-2.5">
            <div
              className="w-7 h-7 rounded-full shrink-0"
              style={{ background: `${accent}33`, border: `1.5px solid ${accent}` }}
            />
            <div className="flex-1 space-y-1.5">
              <div className="w-4/5 h-1.5 rounded-full bg-zinc-300/30" />
              <div className="w-3/5 h-1.5 rounded-full bg-zinc-500/25" />
            </div>
          </div>
        </div>
      </div>
    );
  }

  if (asset.fileType === "model3d") {
    return (
      <div className={`w-full h-full bg-[#1a1d24] grid-3d-bg ${pad} flex flex-col justify-between relative overflow-hidden`}>
        <div className="absolute top-0 inset-x-0 h-[2px]" style={{ background: accent }} />
        <div className="thumbnail-heading flex items-center justify-between text-xs font-mono">
          <span className="inline-flex items-center gap-1.5 font-semibold" style={{ color: accent }}>
            <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
            {asset.format}
          </span>
          <span className="thumbnail-size text-zinc-500">{formatBytes(asset.sizeBytes)}</span>
        </div>
        <div className="thumbnail-body my-auto flex items-center justify-center">
          <svg className="w-14 h-14" viewBox="0 0 64 64" fill="none" stroke={accent} strokeWidth="1.35">
            <polygon points="32,8 54,20 54,44 32,56 10,44 10,20" fill={accent} fillOpacity="0.08" />
            <polyline points="10,20 32,32 54,20" />
            <line x1="32" y1="32" x2="32" y2="56" />
          </svg>
        </div>
      </div>
    );
  }

  if (asset.fileType === "audio") {
    const bars = [26, 48, 72, 38, 86, 62, 95, 54, 78, 42, 66, 88, 50, 32, 60, 40, 24];
    return (
      <div className={`w-full h-full bg-[#1e1e23] ${pad} flex flex-col justify-between relative overflow-hidden`}>
        <div className="absolute top-0 inset-x-0 h-[2px]" style={{ background: accent }} />
        <div className="thumbnail-heading flex items-center justify-between text-xs font-mono">
          <span className="inline-flex items-center gap-1.5 font-semibold" style={{ color: accent }}>
            <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
            {asset.format}
          </span>
          <span className="thumbnail-size text-zinc-500">{formatBytes(asset.sizeBytes)}</span>
        </div>
        <div className="thumbnail-body my-auto h-11 flex items-center justify-center gap-[3px]">
          {bars.map((h, i) => (
            <span
              key={i}
              className="w-[3px] rounded-full"
              style={{ height: `${h}%`, background: accent, opacity: i < 8 ? 0.9 : 0.32 }}
            />
          ))}
        </div>
      </div>
    );
  }

  // TXT / MD / PSD / Generic Lightweight Card
  return (
    <div className={`w-full h-full bg-[#1e1e23] ${pad} flex flex-col justify-between relative overflow-hidden`}>
      <div className="absolute top-0 inset-x-0 h-[2px]" style={{ background: accent }} />
      <div className="thumbnail-heading flex items-center justify-between text-xs font-mono">
        <span className="inline-flex items-center gap-1.5 font-semibold" style={{ color: accent }}>
          <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
          {asset.format}
        </span>
        <span className="thumbnail-size text-zinc-500">{formatBytes(asset.sizeBytes)}</span>
      </div>
      <div className="thumbnail-body my-auto font-mono text-xs text-zinc-400 line-clamp-3 leading-relaxed">
        {asset.demoText || asset.note || asset.name}
      </div>
    </div>
  );
};
